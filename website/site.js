// The site root, from this script's own address (site.js sits at the root).
const siteRoot = new URL(".", document.currentScript.src);

// Graphics card choice: NVIDIA swaps the ISO links and the image name.
// Remembered per browser; ?gpu=nvidia in the address selects it too.
const setGpu = (gpu) => {
  const nvidia = gpu === "nvidia";
  for (const link of document.querySelectorAll("[data-nvidia-href]")) {
    link.dataset.mainHref ??= link.getAttribute("href");
    link.setAttribute("href", nvidia ? link.dataset.nvidiaHref : link.dataset.mainHref);
  }
  for (const el of document.querySelectorAll("[data-nvidia-only]")) el.hidden = !nvidia;
  for (const el of document.querySelectorAll("[data-main-only]")) el.hidden = nvidia;
  for (const el of document.querySelectorAll("[data-image]")) {
    el.textContent = nvidia ? "sterenn-nvidia" : "sterenn";
  }
  document.querySelector(`input[name="gpu"][value="${nvidia ? "nvidia" : "main"}"]`).checked = true;
};
// Only the home pages have the choice (not the documentation pages).
if (document.querySelector('input[name="gpu"]')) {
  let gpu = new URLSearchParams(location.search).get("gpu");
  try { gpu ??= localStorage.getItem("gpu"); } catch {}
  setGpu(gpu);
}
for (const input of document.querySelectorAll('input[name="gpu"]')) {
  input.addEventListener("change", () => {
    setGpu(input.value);
    try { localStorage.setItem("gpu", input.value); } catch {}
  });
}

// The words the scripts show, in the page's language (#labels, from
// website/templates/layout.html)
const labels = Object.fromEntries(
  [...(document.getElementById("labels")?.content.querySelectorAll("[data-label]") ?? [])]
    .map((label) => [label.dataset.label, label.textContent]),
);

// On a phone, the download panel sends the page to the computer: the share
// sheet, or its address copied
for (const share of document.querySelectorAll("[data-share]")) {
  share.addEventListener("click", async () => {
    const url = `${location.href.split("#")[0]}#download`;
    try {
      if (navigator.share) await navigator.share({ title: document.title, url });
      else {
        await navigator.clipboard.writeText(url);
        share.textContent = labels.copied;
      }
    } catch {}
  });
}

// Screen readers do not always read a button whose label changes, so the
// result is also said in a hidden status region.
const copyButtons = document.querySelectorAll("[data-copy]");
let copyStatus;
if (copyButtons.length) {
  copyStatus = document.createElement("span");
  copyStatus.className = "visually-hidden";
  copyStatus.setAttribute("role", "status");
  document.body.append(copyStatus);
}
for (const button of copyButtons) {
  button.addEventListener("click", async () => {
    const text = button.previousElementSibling.innerText;
    try {
      await navigator.clipboard.writeText(text);
      button.textContent = labels.copied;
    } catch {
      button.textContent = labels.failed;
    }
    copyStatus.textContent = button.textContent;
    setTimeout(() => {
      button.textContent = labels.copy;
      copyStatus.textContent = "";
    }, 2000);
  });
}

// Dates (screenshots page): written as 2026-11-13 by build.sh, shown in the
// page language.
for (const time of document.querySelectorAll("time[datetime]")) {
  const date = new Date(`${time.dateTime}T12:00:00Z`);
  if (!Number.isNaN(date.getTime())) {
    time.textContent = date.toLocaleDateString(document.documentElement.lang, {
      day: "numeric", month: "long", year: "numeric", timeZone: "UTC",
    });
  }
}

// Language and site menus: close them on a click elsewhere or with Escape.
const menus = document.querySelectorAll(".top details");
document.addEventListener("click", (event) => {
  for (const menu of menus) {
    if (menu.open && !menu.contains(event.target)) menu.open = false;
  }
});
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  for (const menu of menus) {
    if (menu.open) {
      menu.open = false;
      menu.querySelector("summary").focus();
    }
  }
});
for (const menu of menus) {
  menu.addEventListener("toggle", () => {
    if (menu.open) for (const other of menus) if (other !== menu) other.open = false;
  });
  // Choosing a link closes the menu, as in an app: it does not stay open
  // until the next page shows, nor when the visitor comes back to this one
  menu.addEventListener("click", (event) => {
    if (!event.target.closest("ul a")) return;
    const focused = menu.contains(document.activeElement);
    menu.open = false;
    if (focused) menu.querySelector("summary").focus();
  });
}

// Page not found: the text in the language of the folder asked for (/fr/...).
const folder = location.pathname.split("/")[1].toLowerCase();
const lost = [...document.querySelectorAll("[data-lost]")].find((text) => text.dataset.lost === folder);
if (lost) {
  for (const text of document.querySelectorAll("[data-lost]")) text.hidden = text !== lost;
  document.documentElement.lang = lost.lang;
  document.title = `${lost.querySelector("h1").textContent} · Sterenn OS`;
  document.querySelector(".brand").href = lost.querySelector("a").href;
}

// Documentation side menu: marks the section being read, and on phones
// folds into a bar that names it.
const docSide = document.querySelector(".doc-side");
if (docSide) {
  const toggle = docSide.querySelector(".doc-toggle");
  const current = toggle.querySelector("span");
  const links = [...docSide.querySelectorAll('.doc-nav a[href^="#"]')];
  const targets = links.map((link) => document.getElementById(link.hash.slice(1))).filter(Boolean);
  const setOpen = (open) => {
    docSide.classList.toggle("open", open);
    toggle.setAttribute("aria-expanded", String(open));
  };
  toggle.addEventListener("click", () => setOpen(!docSide.classList.contains("open")));
  for (const link of links) link.addEventListener("click", () => setOpen(false));
  document.addEventListener("click", (event) => {
    if (!docSide.contains(event.target)) setOpen(false);
  });

  // The section being read: the last one whose title went above the middle
  // of the screen
  const mark = () => {
    const line = window.innerHeight * 0.35;
    let active = targets[0];
    for (const target of targets) {
      if (target.getBoundingClientRect().top <= line) active = target;
    }
    for (const link of links) {
      if (link.hash === `#${active?.id}`) {
        link.setAttribute("aria-current", "location");
        current.textContent = link.textContent;
      } else {
        link.removeAttribute("aria-current");
      }
    }
  };
  // A menu taller than its box: scroll it to show this page's entry and its
  // sections (once the fonts give the lines their height)
  const here = docSide.querySelector('.doc-nav a[aria-current="page"]')?.parentElement;
  if (here) {
    document.fonts.ready.then(() => {
      const box = docSide.getBoundingClientRect();
      const item = here.getBoundingClientRect();
      const by = Math.min(item.bottom - box.bottom + 24, item.top - box.top);
      if (by > 0) docSide.scrollTop += by;
    });
  }

  let queued = false;
  window.addEventListener("scroll", () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => { queued = false; mark(); });
  }, { passive: true });
  mark();
}

// Documentation search: Pagefind, a static index built with the site
// (.github/workflows/pages.yml). The button shows only when the index is
// there, so a site built without it has no broken search.
const searchButton = document.querySelector("[data-search]");
if (searchButton) {
  let pagefind;
  let dialog;
  const escape = (text) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  // Pagefind marks the words found with <mark> and escapes the rest
  // With no match, Pagefind tries shorter and shorter prefixes, down to one
  // letter: a typo then finds the "X" of a list. Such pages are left out.
  const close = (query, excerpt) => {
    const longest = Math.max(...query.split(/\s+/).map((word) => word.length));
    return [...excerpt.matchAll(/<mark>(.*?)<\/mark>/g)]
      .some(([, word]) => word.replace(/[^\p{L}\p{N}]/gu, "").length >= Math.min(longest, 3));
  };
  const plain = (text) => (text ?? "").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  let queryWords = [];
  const titled = (sub) => (queryWords.some((word) => plain(sub.title).includes(word)) ? 1 : 0);
  const weight = (sub) => (sub.weighted_locations ?? []).reduce((sum, at) => sum + (at.balanced_score ?? at.weight ?? 0), 0);
  const results = async (query) => {
    const found = await pagefind.debouncedSearch(query, {}, 150);
    if (found === null) return null;
    queryWords = query.split(/\s+/).map(plain).filter((word) => word.length >= 2);
    const items = [];
    for (const result of found.results.slice(0, 6)) {
      const data = await result.data();
      if (!close(query, data.excerpt)) continue;
      // The parts of the page that answer best first: a title with the word
      // ("Wi-Fi" for wifi), then Pagefind's weight of the words found
      const subs = [...(data.sub_results?.length ? data.sub_results : [data])];
      subs.sort((a, b) => titled(b) - titled(a) || weight(b) - weight(a));
      for (const sub of subs.slice(0, 3)) {
        items.push(`<li><a href="${escape(sub.url)}"><strong>${escape(sub.title ?? data.meta.title)}</strong><span>${sub.excerpt}</span></a></li>`);
      }
    }
    return items.length ? items.join("") : `<li class="empty">${labels.none}</li>`;
  };
  const open = async () => {
    if (!dialog) {
      dialog = document.createElement("dialog");
      dialog.className = "search";
      dialog.innerHTML = `<form method="dialog" role="search"><svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/></svg><input type="search" aria-label="${labels.search}" placeholder="${labels.search}" autocomplete="off"><button class="close" value="close">${labels.close}</button></form><ol aria-live="polite"></ol>`;
      document.body.append(dialog);
      const input = dialog.querySelector("input");
      const list = dialog.querySelector("ol");
      input.addEventListener("input", async () => {
        const query = input.value.trim();
        if (!query) { list.innerHTML = ""; return; }
        const html = await results(query);
        if (html !== null) list.innerHTML = html;
      });
      input.addEventListener("keydown", (event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          list.querySelector("a")?.click();
        }
      });
      dialog.addEventListener("click", (event) => {
        if (event.target === dialog || event.target.closest("a")) dialog.close();
      });
    }
    dialog.showModal();
    dialog.querySelector("input").select();
  };
  // The search code (45 KB) loads on the first search only: a look at the
  // index's small entry file tells whether to show the button
  let loading;
  const start = async () => {
    loading ??= import(new URL("pagefind/pagefind.js", siteRoot).href).then(async (module) => {
      pagefind = module;
      await pagefind.options({ baseUrl: siteRoot.pathname });
    });
    await loading;
    await open();
  };
  fetch(new URL("pagefind/pagefind-entry.json", siteRoot)).then(async (response) => {
    if (!response.ok) return;
    searchButton.hidden = false;
    searchButton.addEventListener("click", () => start().catch(() => {}));
    // docs/?search=words: the search opens on them (Control Center's
    // toolbox, when its own search finds nothing better)
    const asked = new URLSearchParams(location.search).get("search");
    if (asked) {
      await start();
      const input = dialog.querySelector("input");
      input.value = asked;
      input.dispatchEvent(new Event("input"));
    }
    document.addEventListener("keydown", (event) => {
      if (event.key === "/" && !event.target.closest("input, textarea") && !dialog?.open) {
        event.preventDefault();
        start().catch(() => {});
      }
    });
  }).catch(() => {});
}

// Why: under the picture of a point, buttons to the previous and next
// points, and where this one stands among them. Only the points that have
// a picture count (one new to the next stable image is not there yet). The
// points themselves need no script.
for (const reason of document.querySelectorAll(".reason")) {
  const points = [...reason.querySelectorAll(":scope > input")]
    .map((input) => ({ input, figure: input.nextElementSibling?.nextElementSibling }))
    .filter(({ figure }) => figure?.matches("figure"));
  if (points.length < 2) continue;
  points.forEach(({ input, figure }, i) => {
    const caption = figure.querySelector("figcaption");
    if (!caption) return;
    // The caption and the count, read out with each button
    const words = document.createElement("span");
    words.id = `${input.id}-caption`;
    words.append(...caption.childNodes);
    const count = document.createElement("span");
    count.className = "count";
    count.textContent = `${i + 1} / ${points.length}`;
    words.append(" ", count);
    const turn = (step, label, arrow) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "turn";
      button.dataset.turn = step;
      button.setAttribute("aria-label", label);
      button.setAttribute("aria-describedby", words.id);
      button.textContent = arrow;
      // The point is chosen as with a click on it; the focus goes to the
      // same button under the new picture, this one being hidden now
      button.addEventListener("click", () => {
        const next = points[(i + step + points.length) % points.length];
        next.input.checked = true;
        next.figure.querySelector(`.turn[data-turn="${step}"]`)?.focus();
      });
      return button;
    };
    caption.classList.add("has-turns");
    caption.replaceChildren(turn(-1, labels.previous, "←"), words, turn(1, labels.next, "→"));
  });
}

// Phones and tablets: the picture of the point above closes as the touched
// one opens. The touched point stays under the finger, then its picture
// comes into view when it opens below the screen.
const stacked = matchMedia("(max-width: 899px)");
for (const label of document.querySelectorAll(".reason > label.point")) {
  const input = label.previousElementSibling;
  let before = null;
  label.addEventListener("click", () => {
    before = label.getBoundingClientRect().top;
    requestAnimationFrame(() => { before = null; });
  });
  input?.addEventListener("change", () => {
    if (before === null || !stacked.matches) return;
    const moved = label.getBoundingClientRect().top - before;
    if (moved) window.scrollBy({ top: moved, behavior: "instant" });
    const figure = label.nextElementSibling;
    if (!figure?.matches("figure")) return;
    const header = document.querySelector(".site-header")?.offsetHeight ?? 0;
    const below = figure.getBoundingClientRect().bottom + 12 - innerHeight;
    const room = label.getBoundingClientRect().top - header - 8;
    if (below > 0 && room > 0) window.scrollBy({ top: Math.min(below, room) });
  });
}

// Screenshots, and the pictures of the guide and of the Why page: a full
// size viewer instead of opening the image alone; the link still works
// without JavaScript.
const shotLinks = [...document.querySelectorAll(".stage > .shot-link, .gallery figure > a, .reason figure > a, .shot .enlarge")];
if (shotLinks.length && window.HTMLDialogElement) {
  const viewer = document.createElement("dialog");
  viewer.className = "lightbox";
  viewer.innerHTML = `<header><button type="button" data-zoom aria-pressed="false" hidden>${labels.zoom}</button><button type="button" data-step="-1" aria-label="${labels.previous}">←</button><button type="button" data-step="1" aria-label="${labels.next}">→</button><button type="button" data-close aria-label="${labels.close}">✕</button></header><div class="frame"><img alt=""></div><div class="caption"></div>`;
  document.body.append(viewer);
  const image = viewer.querySelector("img");
  const frame = viewer.querySelector(".frame");
  const zoom = viewer.querySelector("[data-zoom]");
  const caption = viewer.querySelector(".caption");
  let index = 0;
  // Zoom: the picture at its real size, to scroll around on a small screen;
  // offered only when the screen shows it smaller than that
  // The zoomed picture is scrolled with the arrow keys too: its frame takes
  // the focus. A whole screen opens on its middle, where the window is.
  const setZoom = (on) => {
    viewer.classList.toggle("zoomed", on);
    zoom.setAttribute("aria-pressed", String(on));
    if (on) {
      frame.tabIndex = 0;
      frame.focus();
      const whole = image.naturalWidth >= 1920;
      frame.scrollLeft = whole ? (frame.scrollWidth - frame.clientWidth) / 2 : 0;
      frame.scrollTop = whole ? (frame.scrollHeight - frame.clientHeight) / 2 : 0;
    } else {
      frame.removeAttribute("tabindex");
    }
  };
  image.addEventListener("load", () => {
    zoom.hidden = image.naturalWidth <= frame.clientWidth + 1 && !viewer.classList.contains("zoomed");
  });
  // The whole screen (1920 px), unless its window would show smaller in it
  // than on the page, as on a phone or a tablet: then the window alone, the
  // width of the screen (Zoom shows it at its real size)
  const alone = (picture) => {
    const screen = Math.min(innerWidth - 32, (innerHeight - 120) * 16 / 9);
    return picture.clientWidth > screen * (picture.naturalWidth || 1920) / 1920;
  };
  const show = (i) => {
    index = (i + shotLinks.length) % shotLinks.length;
    const link = shotLinks[index];
    // A home window has no figure: the link holds the picture
    const figure = link.closest("figure") ?? link;
    const picture = figure.querySelector("img");
    setZoom(false);
    // The full picture in the format the page's one came in (AVIF or WebP)
    const full = /\.avif(\?|$)/.test(picture.currentSrc) ? link.href.replace(/\.webp(?=\?|$)/, ".avif") : link.href;
    image.src = alone(picture) ? picture.currentSrc || full : full;
    image.alt = picture.alt;
    const figcaption = figure.querySelector("figcaption")?.cloneNode(true);
    // Without what only the page needs: the guide's Enlarge link, the Why
    // page's buttons and count, and their ids
    figcaption?.querySelectorAll(".enlarge, .turn, .count").forEach((el) => el.remove());
    figcaption?.querySelectorAll("[id]").forEach((el) => el.removeAttribute("id"));
    // ... and the chapter's title is its caption
    caption.innerHTML = figcaption ? figcaption.innerHTML.trim() : "";
    if (!figcaption) caption.textContent = link.closest("section")?.querySelector("h2")?.textContent ?? "";
  };
  shotLinks.forEach((link, i) => {
    const open = (event) => {
      event.preventDefault();
      show(i);
      viewer.showModal();
    };
    link.addEventListener("click", open);
    // In the guide, the picture opens it too (its link is for the keyboard)
    if (link.matches(".enlarge")) {
      const picture = link.closest("figure").querySelector("img");
      picture.classList.add("opens");
      picture.addEventListener("click", open);
    }
  });
  viewer.addEventListener("click", (event) => {
    const step = event.target.closest("[data-step]");
    if (step) show(index + Number(step.dataset.step));
    else if (event.target.closest("[data-zoom]") || (event.target === image && !zoom.hidden)) setZoom(!viewer.classList.contains("zoomed"));
    else if (event.target.closest("[data-close]") || event.target === viewer || event.target === frame) viewer.close();
  });
  viewer.addEventListener("keydown", (event) => {
    if (viewer.classList.contains("zoomed")) return;
    if (event.key === "ArrowLeft") show(index - 1);
    if (event.key === "ArrowRight") show(index + 1);
  });
}

// The guide, readable without the internet (sw.js): once a guide page has
// been open, the browser keeps the pages of its language and what they need
const guideNav = document.getElementById("doc-nav");
if (guideNav && "serviceWorker" in navigator && window.isSecureContext) {
  addEventListener("load", () => {
    navigator.serviceWorker.register(new URL("sw.js", siteRoot), { scope: siteRoot.pathname })
      .then(() => navigator.serviceWorker.ready)
      .then((registration) => {
        // Not on a connection the visitor asked to spare (Save-Data): only
        // the pages read are kept then
        if (navigator.connection?.saveData) return;
        const pages = [...guideNav.querySelectorAll("a")].map((link) => link.href.split("#")[0]);
        const used = performance.getEntriesByType("resource").map((entry) => entry.name);
        registration.active?.postMessage({ guide: [...new Set([...used, ...pages])] });
      })
      .catch(() => {});
  });
}

// Language menu: the page in the other language opens at the same place,
// with the same points chosen on the Why page. Every language has the same
// ids (build.sh checks it), so the place is the last one above the top of
// the screen, and how far the screen has gone towards the next one.
const placeKey = "sterenn-place";
const contentTop = () => (document.querySelector(".site-header")?.offsetHeight ?? 0) + 1;
// The ids that scroll with the page (not those of the guide's side menu)
const marks = () => [...document.querySelectorAll("main [id]:not(input)")].filter((el) => {
  if (!el.getClientRects().length) return false;
  for (let box = el; box && box.tagName !== "MAIN"; box = box.parentElement) {
    if (["sticky", "fixed"].includes(getComputedStyle(box).position)) return false;
  }
  return true;
});
const pageTops = () => marks().map((el) => ({ id: el.id, top: el.getBoundingClientRect().top + scrollY }));
const placeNow = () => {
  const line = scrollY + contentTop();
  const tops = pageTops();
  const above = tops.filter((mark) => mark.top <= line);
  if (!above.length) return null;
  const mark = above.reduce((a, b) => (b.top >= a.top ? b : a));
  const next = Math.min(...tops.map((m) => m.top).filter((top) => top > mark.top), document.documentElement.scrollHeight);
  return { id: mark.id, ratio: (line - mark.top) / Math.max(next - mark.top, 1) };
};
const goToPlace = ({ id, ratio }) => {
  const tops = pageTops();
  const mark = tops.find((m) => m.id === id);
  if (!mark) return;
  const next = Math.min(...tops.map((m) => m.top).filter((top) => top > mark.top), document.documentElement.scrollHeight);
  window.scrollTo({ top: mark.top + ratio * (next - mark.top) - contentTop(), behavior: "instant" });
};
for (const link of document.querySelectorAll(".lang a[hreflang]")) {
  link.addEventListener("click", () => {
    try {
      sessionStorage.setItem(placeKey, JSON.stringify({
        to: new URL(link.href).pathname,
        at: Date.now(),
        place: placeNow(),
        chosen: [...document.querySelectorAll(".reason > input:checked")].map((input) => input.id),
      }));
    } catch {}
  });
}
try {
  const saved = JSON.parse(sessionStorage.getItem(placeKey));
  sessionStorage.removeItem(placeKey);
  if (saved?.to === location.pathname && Date.now() - saved.at < 15000 && !location.hash) {
    for (const id of saved.chosen ?? []) {
      const input = document.getElementById(id);
      if (input?.type === "radio") input.checked = true;
    }
    if (saved.place) {
      goToPlace(saved.place);
      // Once the fonts are there the lines take their own height: again,
      // unless the visitor has scrolled since
      const set = scrollY;
      document.fonts.ready.then(() => {
        if (Math.abs(scrollY - set) < 2) goToPlace(saved.place);
      });
    }
  }
} catch {}
