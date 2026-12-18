// Sterenn Download Manager: one extension for the browsers based on Firefox
// and on Chrome. A download that fails starts again by itself while the browser
// can resume it (even without Sterenn OS). On Sterenn OS, a large file goes
// to the Downloads app's engine once it checked that the site gives it the
// same file in parts, and every download shows in the app's list.
// Private windows only when the person turned on "Private windows too" in
// the app and allowed the extension there. Nothing from the pages (no
// content script, no access to the sites), no cookies: the engine asks the
// site itself. Its button counts the files downloading and opens the app.
// The engine is reached through the native messaging host
// io.github.sterenn_os.downloads, a relay Sterenn OS puts in the browser's
// own folder; it answers the messages that carry a number ("n").
"use strict";

const api = globalThis.browser ?? globalThis.chrome;
const HOST = "io.github.sterenn_os.downloads";
const MENU = "sterenn-download";
/** From this size on (bytes) the engine receives a file better */
const LARGE = 100_000_000;
/** How long the engine has to answer; then the browser goes on alone */
const ANSWER_MS = 5000;
/** With nothing left to tell for this long, the connection closes */
const QUIET_MS = 30_000;
/** How often the progress is told while the browser downloads */
const PROGRESS_MS = 1000;
/** A new download's size: looked for this often, this long */
const SOON_MS = 100;
const SIZE_MS = 5000;
/** No Sterenn OS on the other side: the next try waits this long */
const ABSENT_MS = 60_000;
/** The button's count: white, the number in the logo's dark blue */
const BADGE = "#ffffff";
const BADGE_TEXT = "#142c68";
/** The errors after which a download is worth resuming */
const WORTH_AGAIN = new Set([
  "NETWORK_FAILED",
  "NETWORK_TIMEOUT",
  "NETWORK_DISCONNECTED",
  "NETWORK_SERVER_DOWN",
  "SERVER_FAILED",
  "SERVER_UNREACHABLE",
  "SERVER_CONTENT_LENGTH_MISMATCH",
  "CRASH",
  "USER_SHUTDOWN",
]);

let port = null;
/** The engine's hello once heard; greeting: the promise of it */
let hello = null;
let greeting = null;
let absentUntil = 0;
let asked = 0;
let quietTimer = 0;
let progressTimer = 0;
const answers = new Map();
/** Downloads offered to the engine, waiting for its answer */
const handing = new Set();
/** Downloads the engine took: the browser's copy is gone */
const handed = new Set();
/** Downloads already looked at for a hand-over */
const considered = new Set();
/** Tries of each failed download, kept while the browser runs */
let tries = new Map();
/** What the button shows: files downloading now, and whether the Downloads
 * window can open (Sterenn OS there, the app allowed on this account) */
let running = 0;
let usable = false;
/** Private windows allowed, as the last hello told */
let lastAllowed = null;

const isWeb = (link) => /^https?:\/\//i.test(link ?? "");
const linkOf = (item) => item.finalUrl || item.url || "";
const sizeOf = (item) => (item.totalBytes > 0 ? item.totalBytes : item.fileSize > 0 ? item.fileSize : 0);
const nameOf = (path) => path.slice(path.lastIndexOf("/") + 1);
const folderOf = (path) => path.slice(0, Math.max(path.lastIndexOf("/"), 0));

// The connection to the engine

function closed(which) {
  if (port !== which) return;
  if (!hello) {
    absentUntil = Date.now() + ABSENT_MS;
    usable = false;
  }
  running = 0;
  button();
  port = null;
  hello = null;
  greeting = null;
  clearInterval(progressTimer);
  progressTimer = 0;
  for (const done of [...answers.values()]) done(null);
  answers.clear();
}

/** The port to the engine, opened when needed; null without Sterenn OS */
function open() {
  if (port) return port;
  if (Date.now() < absentUntil) return null;
  let opened;
  try {
    opened = api.runtime.connectNative(HOST);
  } catch {
    absentUntil = Date.now() + ABSENT_MS;
    return null;
  }
  port = opened;
  opened.onMessage.addListener(received);
  opened.onDisconnect.addListener(() => closed(opened));
  greeting = greet().then((answer) => {
    hello = answer;
    usable = Boolean(answer?.window);
    button();
    if (answer) sync();
    return answer;
  });
  return port;
}

/** Protocol 2: the version, and whether it may see private windows */
async function greet() {
  lastAllowed = Boolean(await api.extension.isAllowedIncognitoAccess().catch(() => false));
  const extension = api.runtime.getManifest().version;
  return request({ type: "hello", version: 2, extension, private: lastAllowed });
}

/** The person wants private windows' downloads too (and allowed them) */
const privateToo = () => hello?.private === true;

/** A message that has an answer: the answer, or null after ANSWER_MS */
function request(message) {
  if (!port) return Promise.resolve(null);
  const n = ++asked;
  return new Promise((resolve) => {
    const timer = setTimeout(() => answered(null), ANSWER_MS);
    function answered(answer) {
      clearTimeout(timer);
      answers.delete(n);
      resolve(answer);
    }
    answers.set(n, answered);
    try {
      port.postMessage({ ...message, n });
    } catch {
      answered(null);
    }
  });
}

/** The engine's hello, or null without Sterenn OS */
async function engine() {
  if (!open()) return null;
  awake();
  await greeting;
  // As the engine said it last (its settings may have changed since)
  return hello;
}

/** A message without an answer, once the engine said hello */
async function tell(message) {
  if (!(await engine()) || !port) return;
  try {
    port.postMessage(message);
  } catch {
    // The engine went: the next message opens a new connection
  }
}

function received(message) {
  if (typeof message !== "object" || message === null) return;
  if (message.type === "act") {
    act(message);
    return;
  }
  if (message.type === "count") {
    running = Number.isInteger(message.running) && message.running > 0 ? message.running : 0;
    button();
    return;
  }
  // The person changed them in the app's Settings, while connected
  if (message.type === "settings") {
    if (!hello) return;
    hello = { ...hello, take: message.take === true, private: message.private === true };
    if (privateToo()) sync();
    return;
  }
  // While files arrive or the app's window is open: the connection stays
  if (message.type === "tick") {
    awake();
    return;
  }
  answers.get(message.n)?.(message);
}

/** The connection stays while something is on its way */
function awake() {
  clearTimeout(quietTimer);
  quietTimer = setTimeout(rest, QUIET_MS);
}

async function rest() {
  const ours = await api.downloads.search({ state: "in_progress" });
  // While files download, the button keeps counting them
  if (handing.size || running || ours.some(shown)) {
    awake();
    return;
  }
  const which = port;
  // Gone on purpose: the app does not take it for a removed extension
  bye(which);
  which?.disconnect();
  closed(which);
}

function bye(which) {
  try {
    which?.postMessage({ type: "bye" });
  } catch {
    // Already closed
  }
}

// The browser unloads this background when it sleeps
api.runtime.onSuspend?.addListener(() => bye(port));

// What the engine hears about the browser's downloads

function shown(item) {
  return (
    (!item.incognito || privateToo()) &&
    !handing.has(item.id) &&
    !handed.has(item.id) &&
    Boolean(item.filename)
  );
}

function described(item) {
  return {
    id: item.id,
    link: isWeb(linkOf(item)) ? linkOf(item) : "",
    file: item.filename,
    size: sizeOf(item) || null,
    got: item.bytesReceived,
    state: item.state,
    paused: Boolean(item.paused),
    error: item.error ?? "",
    mime: item.mime ?? "",
    started: Date.parse(item.startTime) || 0,
    ended: Date.parse(item.endTime ?? "") || 0,
    retry: tries.has(item.id) && Boolean(item.canResume),
    ...(item.incognito ? { private: true } : {}),
  };
}

/** The latest downloads, once the engine said hello */
async function sync() {
  const items = (await api.downloads.search({ orderBy: ["-startTime"], limit: 100 })).filter(shown);
  if (items.length) tell({ type: "mirror", items: items.map(described) });
  if (items.some((item) => item.state === "in_progress")) follow();
}

/** The progress of the browser's downloads, while there are some */
function follow() {
  if (progressTimer || !hello) return;
  progressTimer = setInterval(async () => {
    const running = (await api.downloads.search({ state: "in_progress" })).filter(shown);
    if (!running.length || !hello) {
      clearInterval(progressTimer);
      progressTimer = 0;
      return;
    }
    // Firefox learns a download's size without an event: a file found
    // large here is offered to the engine
    const large = running.filter((item) => !considered.has(item.id) && isLarge(item));
    for (const item of large) consider(item);
    const told = running.filter((item) => !large.includes(item));
    if (told.length) tell({ type: "mirror", items: told.map(described) });
  }, PROGRESS_MS);
}

/** The window asked something of a download the browser receives */
async function act(message) {
  const id = Number(message.id);
  const acts = { pause: "pause", resume: "resume", cancel: "cancel" };
  const name = acts[message.act];
  if (!name || !Number.isInteger(id)) return;
  try {
    await api.downloads[name](id);
  } catch {
    // Not done: the window learns how it stands now, or that the browser
    // no longer has it (its line goes)
    const [item] = await api.downloads.search({ id });
    if (!item) tell({ type: "erased", ids: [id] });
    else if (shown(item)) tell({ type: "mirror", items: [described(item)] });
  }
}

// Large files: to the engine, when it can do better

function isLarge(item) {
  return (
    item.state === "in_progress" &&
    sizeOf(item) >= LARGE &&
    isWeb(linkOf(item)) &&
    item.danger === "safe" &&
    Boolean(item.filename)
  );
}

/** True once the engine has the file and the browser let go of its own */
async function handOver(item) {
  const greeted = await engine();
  if (!greeted?.take) return false;
  handing.add(item.id);
  try {
    const answer = await request({
      type: "take",
      id: item.id,
      link: linkOf(item),
      name: nameOf(item.filename),
      folder: folderOf(item.filename),
      size: sizeOf(item),
      ...(item.incognito ? { private: true } : {}),
    });
    if (!answer?.ok) return false;
    const [now] = await api.downloads.search({ id: item.id });
    if (!now || now.state !== "in_progress") {
      // The browser finished first, or stopped: the engine lets it go
      tell({ type: "untake", id: item.id });
      return false;
    }
    handed.add(item.id);
    await api.downloads.cancel(item.id).catch(() => {});
    await api.downloads.erase({ id: item.id }).catch(() => {});
    tell({ type: "released", id: item.id });
    return true;
  } finally {
    handing.delete(item.id);
  }
}

async function consider(item) {
  if (handing.has(item.id) || handed.has(item.id)) return;
  if (item.incognito && !(await engine())?.private) return;
  if (!considered.has(item.id) && isLarge(item)) {
    considered.add(item.id);
    if (await handOver(item)) return;
  }
  if (!shown(item)) return;
  tell({ type: "mirror", items: [described(item)] });
  if (item.state === "in_progress") follow();
}

// The button: the files downloading now on it, and a click opens the
// Downloads window (it comes to the front when already open). Without the
// engine, or when a parent did not allow Downloads, it does nothing.

function button() {
  const name = api.i18n.getMessage("extensionName");
  const count = usable && running ? String(running) : "";
  const title = count ? `${name}\n${api.i18n.getMessage("downloading", count)}` : name;
  api.action.setBadgeText({ text: count }).catch(() => {});
  api.action.setTitle({ title }).catch(() => {});
  (usable ? api.action.enable() : api.action.disable()).catch(() => {});
}

api.action.setBadgeBackgroundColor({ color: BADGE }).catch(() => {});
api.action.setBadgeTextColor({ color: BADGE_TEXT }).catch(() => {});

api.action.onClicked.addListener(async () => {
  if ((await engine())?.window) tell({ type: "show" });
});

// Back in the browser: the count again, which may have changed meanwhile.
// Leaving it too: the app's Settings then knows of a change made here
// (private windows allowed, or not), which a new hello tells.
api.windows.onFocusChanged.addListener(async (id) => {
  if (id !== api.windows.WINDOW_ID_NONE) {
    engine();
    return;
  }
  const allowed = Boolean(await api.extension.isAllowedIncognitoAccess().catch(() => false));
  if (lastAllowed === null || allowed === lastAllowed) return;
  if (!port) {
    engine();
    return;
  }
  greeting = greet().then((answer) => {
    hello = answer ?? hello;
    return hello;
  });
});

// The safety net: a failed download starts again after 5 s, then less and
// less often, up to every 5 minutes, while the browser can resume it

async function loadTries() {
  const kept = await api.storage.session.get("tries").catch(() => ({}));
  tries = new Map(Object.entries(kept.tries ?? {}).map(([id, n]) => [Number(id), n]));
}

function keepTries() {
  api.storage.session.set({ tries: Object.fromEntries(tries) }).catch(() => {});
}

const triesLoaded = loadTries();

async function again(item) {
  await triesLoaded;
  if (!item.canResume || !WORTH_AGAIN.has(item.error)) return;
  const n = (tries.get(item.id) ?? 0) + 1;
  tries.set(item.id, n);
  keepTries();
  const wait = Math.min(5000 * 2 ** (n - 1), 300_000);
  // A background may sleep after 30 s: longer waits are alarms
  if (wait < 30_000) setTimeout(() => resume(item.id), wait);
  else api.alarms.create(`again-${item.id}`, { when: Date.now() + wait });
}

async function resume(id) {
  const [item] = await api.downloads.search({ id });
  if (item?.state === "interrupted" && item.canResume) api.downloads.resume(id).catch(() => {});
}

function done(id) {
  if (tries.delete(id)) keepTries();
}

api.alarms.onAlarm.addListener((alarm) => {
  const found = /^again-(\d+)$/.exec(alarm.name);
  if (found) resume(Number(found[1]));
});

// The browser's events

api.downloads.onCreated.addListener((item) => {
  consider(item);
  if (!sizeOf(item)) sized(item.id);
});

/** Firefox learns a new download's size a moment after telling it: a
 * large file then goes to the engine at once, before the next progress */
function sized(id, waited = 0) {
  setTimeout(async () => {
    if (considered.has(id) || handing.has(id) || handed.has(id)) return;
    const [item] = await api.downloads.search({ id });
    if (item?.state !== "in_progress") return;
    if (sizeOf(item)) consider(item);
    else if (waited < SIZE_MS) sized(id, waited + SOON_MS);
  }, SOON_MS);
}

api.downloads.onChanged.addListener(async (delta) => {
  const [item] = await api.downloads.search({ id: delta.id });
  if (!item || (item.incognito && !(await engine())?.private)) return;
  if (delta.state?.current === "interrupted" && !handed.has(item.id)) await again(item);
  if (delta.state?.current === "complete") done(item.id);
  consider(item);
});

api.downloads.onErased.addListener((id) => {
  done(id);
  if (!handed.delete(id)) tell({ type: "erased", ids: [id] });
});

// "Download with Sterenn" on a link: the engine receives it, else the
// browser does

async function menus() {
  await api.contextMenus.removeAll();
  api.contextMenus.create(
    { id: MENU, title: api.i18n.getMessage("menu"), contexts: ["link"] },
    () => void api.runtime.lastError,
  );
}

// Saying hello at once tells the Downloads app that the browser is
// connected: when the extension starts (installed, turned on again, or the
// browser started), not each time its background wakes
let starting = null;
function started() {
  starting ??= (async () => {
    const { on } = await api.storage.session.get("on").catch(() => ({}));
    if (on) return;
    await api.storage.session.set({ on: true }).catch(() => {});
    menus();
    engine();
  })();
  return starting;
}

api.runtime.onInstalled.addListener(started);
api.runtime.onStartup.addListener(started);
started();

api.contextMenus.onClicked.addListener(async (info, tab) => {
  const link = info.linkUrl;
  if (info.menuItemId !== MENU || !link) return;
  const greeted = isWeb(link) ? await engine() : null;
  const incognito = Boolean(tab?.incognito);
  if (greeted && (!incognito || greeted.private)) {
    const answer = await request({ type: "take", link, menu: true, ...(incognito ? { private: true } : {}) });
    if (answer?.ok) return;
  }
  // Firefox keeps a private tab's download private when told so; Chrome
  // knows no such option, and downloads there as its window says
  const firefox = typeof api.runtime.getBrowserInfo === "function";
  const options = firefox && incognito ? { url: link, incognito: true } : { url: link };
  api.downloads.download(options).catch(() => {});
});
