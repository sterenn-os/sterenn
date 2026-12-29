// The site root, from this script's own address (site.js sits at the root).
const siteRoot = new URL(".", document.currentScript.src);

// Page not found (404.html): its header, text and footer in the language of
// the folder asked for (/fr/...), in place of the English ones
const lost = document.querySelector(`template[data-lost="${location.pathname.split("/")[1].toLowerCase()}"]`);
if (lost) {
  const own = lost.content.cloneNode(true);
  for (const el of [...document.body.children]) if (el !== document.currentScript) el.remove();
  document.body.prepend(own);
  document.documentElement.lang = lost.lang;
  document.title = `${document.querySelector("h1").textContent} · Sterenn OS`;
}

// Links within the page scroll to their part once it has loaded (style.css)
addEventListener("load", () => setTimeout(() => document.documentElement.classList.add("loaded")));

// Graphics card choice: NVIDIA swaps the ISO links and the image name.
// Remembered per browser. ?gpu=nvidia in the address selects it too.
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
// The button keeps one width, the wider of its two words: it does not move
// under the pointer when it says "Copied" (once the font gives the words
// their width)
if (copyButtons.length) {
  document.fonts.ready.then(() => {
    // (a copy, as the first button may be in a folded part)
    const button = copyButtons[0].cloneNode();
    button.style.visibility = "hidden";
    document.body.append(button);
    const widths = [labels.copy, labels.copied].map((word) => {
      button.textContent = word;
      return button.getBoundingClientRect().width;
    });
    button.remove();
    document.documentElement.style.setProperty("--copy-width", `${Math.ceil(Math.max(...widths))}px`);
  });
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

// Night switch: the system's mode until the visitor picks the other one,
// kept for the next visits. Picking the system's mode again forgets it.
// One in the top bar, one in the site menu for phones.
const themeSwitches = document.querySelectorAll(".top .theme");
if (themeSwitches.length) {
  const root = document.documentElement;
  const systemDark = matchMedia("(prefers-color-scheme: dark)");
  const dark = () => (root.dataset.theme ?? (systemDark.matches ? "dark" : "light")) === "dark";
  const show = () => {
    for (const button of themeSwitches) button.setAttribute("aria-pressed", String(dark()));
  };
  const change = () => {
    const theme = dark() ? "light" : "dark";
    const system = theme === (systemDark.matches ? "dark" : "light");
    if (system) delete root.dataset.theme;
    else root.dataset.theme = theme;
    try {
      if (system) localStorage.removeItem("theme");
      else localStorage.setItem("theme", theme);
    } catch {
      // Storage refused (private window): the choice lasts for this page
    }
    show();
  };
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const pick = (event) => {
    if (!document.startViewTransition || still.matches) return change();
    // The new colors open in a circle from the button, wide enough to
    // reach the farthest corner of the window with its soft edge (style.css)
    const box = event.currentTarget.getBoundingClientRect();
    const x = box.left + box.width / 2;
    const y = box.top + box.height / 2;
    const radius = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y)) + 120;
    root.style.setProperty("--reveal-x", `${x}px`);
    root.style.setProperty("--reveal-y", `${y}px`);
    // The colors change once, with the transition or without it when the
    // browser refuses it or does not start it soon (a page in a frame)
    let changed = false;
    const once = () => {
      if (!changed) {
        changed = true;
        change();
      }
    };
    let transition;
    try {
      root.classList.add("theme-change");
      transition = document.startViewTransition(once);
    } catch {
      root.classList.remove("theme-change");
      return once();
    }
    setTimeout(() => {
      if (changed) return;
      transition.skipTransition();
      once();
    }, 300);
    transition.ready.then(() => {
      root.animate(
        { "--reveal": ["0px", `${radius}px`] },
        { duration: 900, easing: "cubic-bezier(.25, .45, .3, 1)", fill: "both", pseudoElement: "::view-transition-new(root)" },
      );
    }, () => {});
    transition.finished.finally(() => {
      root.classList.remove("theme-change");
      root.style.removeProperty("--reveal-x");
      root.style.removeProperty("--reveal-y");
    });
  };
  for (const button of themeSwitches) button.addEventListener("click", pick);
  systemDark.addEventListener("change", show);
  show();
}


// Documentation side menu: marks the section being read, there and in the
// list of the page's sections on wide screens, and on phones folds into a
// bar that names it.
const docSide = document.querySelector(".doc-side");
if (docSide) {
  const toggle = docSide.querySelector(".doc-toggle");
  const current = toggle.querySelector("span");
  const links = [...docSide.querySelectorAll('.doc-nav a[href^="#"]')];
  const marked = [...links, ...document.querySelectorAll('.doc-toc a[href^="#"]')];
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
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !docSide.classList.contains("open")) return;
    setOpen(false);
    toggle.focus();
  });

  // The section being read: the last one whose title went above the middle
  // of the screen
  const mark = () => {
    const line = window.innerHeight * 0.35;
    let active = targets[0];
    for (const target of targets) {
      if (target.getBoundingClientRect().top <= line) active = target;
    }
    for (const link of marked) {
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
  const words = (text) => (text ?? "").toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  // The little words of a question ("how do I", "mot de passe", "does not
  // work"): a page needs every word typed, so the search is made again
  // without them, and they do not count in the titles
  const little = new Set({
    en: "a an the i my me we our you your it its is are am be do does did doesn don isn t how what why where when which who can could to of in on at for with and or this that not work works working",
    fr: "le la les l un une des de du d je j me m mon ma mes tu te t ton ta tes il elle on nous vous votre vos est sont suis ai as a avez comment pourquoi où quand que qu quoi qui ne n pas marche marchent fonctionne fonctionnent veut veux",
    de: "der die das den dem des ein eine einen einem einer ich mein meine mich mir wie was warum wo wann ist sind bin habe hat kann zu und oder mit für im in am auf von es man nicht geht gehen funktioniert funktionieren mache machen will möchte",
    es: "el la los las un una unos unas de del al y o me mi mis yo tu he ha cómo como qué que por para en con es son no funciona funcionan tengo quiere quiero",
    it: "il lo la i gli le l un una uno di del della dei da a al in con su per e o mi mio mia io ho ha come che cosa perché dove quando è non funziona funzionano vuole voglio",
    nl: "de het een ik mijn me mij hoe wat waarom waar wanneer is zijn ben kan van in op met voor en of te niet werkt werken doet wil",
    pl: "i w z na do o jak co czy się mój moja moje mi mnie jest są to nie działa działają chce chcę",
    "pt-BR": "o a os as um uma de do da dos das no na em com por para e ou eu meu minha me como que onde quando é são não funciona funcionam quer quero",
  }[document.documentElement.lang]?.split(" ") ?? []);
  // Pagefind marks the words found with <mark> and escapes the rest.
  // With no match, Pagefind tries shorter and shorter prefixes, down to one
  // letter: a typo then finds the "X" of a list, "polaczenie" finds "polu".
  // A page counts when a word it marks, in its excerpt or in one of its
  // parts, starts like a word asked, accents aside ("dźwięk" for "dzwiek",
  // "größer" for "grosser").
  const fold = (text) => (text ?? "").toLowerCase().normalize("NFD").replaceAll("ß", "ss").replaceAll("ł", "l").replace(/[^\p{L}\p{N}]/gu, "");
  const close = (query, data, whole = false) => {
    const asked = words(query).filter((word) => !little.has(word));
    const starts = (asked.length ? asked : words(query))
      .map((word) => fold(word).slice(0, whole ? undefined : Math.max(3, Math.ceil(word.length * 0.6))));
    return [data, ...(data.sub_results ?? [])].some((part) => [...(part.excerpt ?? "").matchAll(/<mark>(.*?)<\/mark>/g)]
      .some(([, word]) => starts.some((start) => fold(word).startsWith(start))));
  };
  // How well a part's title answers the question: each word of it the
  // title holds, a whole word ("No sound" for "no sound", "websites" for
  // "website") counting more than a word that starts the same ("Printers"
  // for "print", "Kein" for "keinen") or than a part of the title from 4
  // letters ("Wi-Fi" for "wifi"). Between titles that hold as many words, the
  // longer words found tell more ("Bildschirmzeit" rather than "Kinder").
  const near = (a, b) => b.length >= 4 && a.startsWith(b) && a.length - b.length <= 2;
  const titleMatch = (title, asked, typed) => {
    const own = words(title).map(fold);
    const found = asked.map(fold).reduce((sum, word) => {
      if (own.some((w) => w === word || near(w, word))) return sum + 1 + word.length / 100;
      if (own.some((w) => (word.length >= 3 && w.startsWith(word)) || near(word, w))) return sum + 0.5;
      return sum + (word.length >= 4 && fold(title).includes(word) ? 0.5 : 0);
    }, 0);
    // Then the little words it holds ("Pas de son" for "pas de son")
    return found && found + typed.filter((word) => little.has(word) && own.includes(fold(word))).length / 1000;
  };
  const weight = (sub) => (sub.weighted_locations ?? []).reduce((sum, at) => sum + (at.balanced_score ?? at.weight ?? 0), 0);
  // The parts of the first pages, as one list: those whose title answers
  // the question first, whatever their page, then the best three parts of
  // each page in Pagefind's order
  const ranked = async (query, pages) => {
    const asked = words(query).filter((word) => !little.has(word));
    const titled = [];
    const others = [];
    for (const [page, data] of pages.entries()) {
      const subs = (data.sub_results?.length ? data.sub_results : [data])
        .map((sub) => ({ sub, data, page, match: titleMatch(sub.title ?? data.meta.title, asked, words(query)), weight: weight(sub) }));
      titled.push(...subs.filter((one) => one.match > 0));
      others.push(...subs.filter((one) => one.match === 0).sort((a, b) => b.weight - a.weight).slice(0, 3));
    }
    titled.sort((a, b) => b.match - a.match || b.weight - a.weight || a.page - b.page);
    return [...titled, ...others].slice(0, 18);
  };
  // The first pages that hold the words, then those that hold the words
  // that matter
  const pages = async (query, found) => {
    const all = [];
    const seen = new Set();
    const add = async (results, asked, whole = false) => {
      for (const result of results.slice(0, 8)) {
        if (seen.has(result.id)) continue;
        const data = await result.data();
        if (!close(asked, data, whole)) continue;
        seen.add(result.id);
        all.push(data);
      }
    };
    await add(found.results, query);
    const kept = words(query).filter((word) => !little.has(word));
    if (kept.length && kept.join(" ") !== words(query).join(" ")) await add((await pagefind.search(kept.join(" "))).results, kept.join(" "));
    // A word the guide never uses ("höre" in "Ich höre keinen Ton") leaves
    // no part whose title holds every word: each word is then looked for
    // alone
    const answered = all.some((data) => (data.sub_results?.length ? data.sub_results : [data])
      .some((sub) => kept.every((word) => titleMatch(sub.title ?? data.meta.title, [word], []) >= 1)));
    if (!answered && kept.length > 1) {
      for (const word of kept) await add((await pagefind.search(word)).results, word);
    }
    // Still nothing: the first half of each long word, for a form the guide
    // does not use ("druk" for "drukować", where the guide says "Drukuj").
    // The words found must start with all of it.
    if (!all.length) {
      for (const word of kept.filter((one) => one.length >= 6)) {
        const start = word.slice(0, Math.ceil(word.length / 2));
        await add((await pagefind.search(start)).results, start, true);
      }
    }
    return all;
  };
  // The index folds the letters with an accent, but not two of them: a word
  // typed without "ł" in Polish (haslo) or with "ss" in German (grosser) is
  // tried with it (hasło, großer)
  const [usual, special] = { pl: ["l", "ł"], de: ["ss", "ß"] }[document.documentElement.lang] ?? [];
  const spelled = (query) => {
    const [first, ...rest] = query.split(usual);
    return rest.reduce((all, part) => all.flatMap((s) => [`${s}${usual}${part}`, `${s}${special}${part}`]).slice(0, 16), [first]).slice(1);
  };
  const results = async (query) => {
    const found = await pagefind.debouncedSearch(query, {}, 150);
    if (found === null) return null;
    let items = await ranked(query, await pages(query, found));
    if (usual && !items.some((one) => one.match)) {
      for (const other of spelled(query.toLowerCase())) {
        const found = await ranked(other, await pages(other, await pagefind.search(other)));
        if (found.length && (found.some((one) => one.match) || !items.length)) items = found;
        if (found.some((one) => one.match)) break;
      }
    }
    return items.length
      ? items.map(({ sub, data }) => `<li><a href="${escape(sub.url)}"><strong>${escape(sub.title ?? data.meta.title)}</strong><span>${sub.excerpt}</span></a></li>`).join("")
      : `<li class="empty">${labels.none}</li>`;
  };
  const open = () => {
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
        let html;
        try {
          await load();
          html = await results(query);
        } catch {
          html = `<li class="empty">${labels.offline}</li>`;
        }
        if (html !== null && input.value.trim() === query) list.innerHTML = html;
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
    load().catch(() => {});
  };
  // The search code (45 KB) loads on the first search only. A load that
  // failed is made again at the next word typed, under another address: a
  // browser may keep the failure of the first one
  let loading;
  let loads = 0;
  const load = () => {
    loading ??= import(new URL(`pagefind/pagefind.js${loads ? `?${loads}` : ""}`, siteRoot).href)
      .then(async (module) => {
        await module.options({ baseUrl: siteRoot.pathname });
        await module.init();
        pagefind = module;
      })
      .catch((error) => {
        loading = undefined;
        loads += 1;
        throw error;
      });
    return loading;
  };
  // A look at the index's small entry file tells whether to show the button
  fetch(new URL("pagefind/pagefind-entry.json", siteRoot)).then(async (response) => {
    if (!response.ok) return;
    searchButton.hidden = false;
    searchButton.addEventListener("click", open);
    // docs/?search=words: the search opens on them (Control Center's
    // toolbox, when its own search finds nothing better)
    const asked = new URLSearchParams(location.search).get("search");
    if (asked) {
      open();
      const input = dialog.querySelector("input");
      input.value = asked;
      input.dispatchEvent(new Event("input"));
    }
  }).catch(() => {});
}

// Apps: under the picture of a point, buttons to the previous and next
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
      // The point is chosen as with a click on it. The focus goes to the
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

// Apps, where the picture stands beside its points: the pictures of a part
// load as it nears the screen, so that the first choice of a point shows its
// picture at once. Not on a connection the visitor asked to spare
if (matchMedia("(min-width: 900px)").matches && !navigator.connection?.saveData) {
  const near = new IntersectionObserver((parts) => {
    for (const { target, isIntersecting } of parts) {
      if (!isIntersecting) continue;
      near.unobserve(target);
      for (const picture of target.querySelectorAll('img[loading="lazy"]')) picture.loading = "eager";
    }
  }, { rootMargin: "50%" });
  for (const reason of document.querySelectorAll(".reason")) near.observe(reason);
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
    // (its picture has its height before it loads)
    const header = document.querySelector(".site-header")?.offsetHeight ?? 0;
    const below = figure.getBoundingClientRect().bottom + 12 - innerHeight;
    const room = label.getBoundingClientRect().top - header - 8;
    if (below > 0 && room > 0) window.scrollBy({ top: Math.min(below, room) });
  });
}

// Screenshots, and the pictures of the guide and of the Apps page: a full
// size viewer instead of opening the image alone. The link still works
// without JavaScript.
const shotLinks = [...document.querySelectorAll(".window > .shot-link, .gallery figure > a, .reason figure > a, .shot .enlarge")];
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
  // Zoom: the picture at its real size, to scroll around on a small screen.
  // Offered only when the screen shows it smaller than that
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
      // The focus stays in the viewer, where the arrow keys are heard
      if (document.activeElement === frame) (zoom.hidden ? viewer.querySelector("[data-close]") : zoom).focus();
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
    // Without what only the page needs: the guide's Enlarge link, the Apps
    // page's buttons and count, and their ids
    figcaption?.querySelectorAll(".enlarge, .turn, .count").forEach((el) => el.remove());
    figcaption?.querySelectorAll("[id]").forEach((el) => el.removeAttribute("id"));
    // ... and a home tile's title is its caption
    caption.innerHTML = figcaption ? figcaption.innerHTML.trim() : "";
    if (!figcaption) caption.textContent = link.closest(".tile")?.querySelector("h3")?.textContent ?? "";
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
  // The format of the pictures to keep: AVIF, offered first, when this
  // browser reads this picture of one point
  const point = new Image();
  point.src = "data:image/avif;base64,AAAAHGZ0eXBhdmlmAAAAAGF2aWZtaWYxbWlhZgAAAPBtZXRhAAAAAAAAAChoZGxyAAAAAAAAAABwaWN0AAAAAAAAAAAAAAAAbGliYXZpZgAAAAAOcGl0bQAAAAAAAQAAAB5pbG9jAAAAAEQAAAEAAQAAAAEAAAEUAAAAFQAAAChpaW5mAAAAAAABAAAAGmluZmUCAAAAAAEAAGF2MDFDb2xvcgAAAABoaXBycAAAAElpcGNvAAAAFGlzcGUAAAAAAAAAAQAAAAEAAAAOcGl4aQAAAAABCAAAAAxhdjFDgQAcAAAAABNjb2xybmNseAABAAIABoAAAAAXaXBtYQAAAAAAAAABAAEEAQKDBAAAAB1tZGF0EgAKBxgADlgIEDUyCB/wAAEAAh/A";
  const avif = point.decode().then(() => true, () => false);
  addEventListener("load", () => {
    navigator.serviceWorker.register(new URL("sw.js", siteRoot), { scope: siteRoot.pathname })
      .then(() => navigator.serviceWorker.ready)
      .then(async (registration) => {
        // Not on a connection the visitor asked to spare (Save-Data): only
        // the pages read are kept then
        if (navigator.connection?.saveData) return;
        const pages = [...guideNav.querySelectorAll("a")].map((link) => link.href.split("#")[0]);
        const used = performance.getEntriesByType("resource").map((entry) => entry.name);
        registration.active?.postMessage({ guide: [...new Set([...used, ...pages])], avif: await avif });
      })
      .catch(() => {});
  });
}

// Language menu: the page in the other language opens at the same place,
// with the same points chosen on the Apps page. Every language has the same
// ids (tests/check-site-links.py checks it) and the same pictures, so the
// place is the last of them above the top of the screen, and how far the
// screen has gone toward the next one. Above the first one, it is how far
// that one is.
const placeKey = "sterenn-place";
const contentTop = () => (document.querySelector(".site-header")?.offsetHeight ?? 0) + 1;
// The ids and pictures that scroll with the page (not those of the guide's
// side menu)
const marks = () => [...document.querySelectorAll("main [id]:not(input), main .shot")].filter((el) => {
  if (!el.getClientRects().length) return false;
  for (let box = el; box && box.tagName !== "MAIN"; box = box.parentElement) {
    if (["sticky", "fixed"].includes(getComputedStyle(box).position)) return false;
  }
  return true;
});
const pageTops = () => {
  let pictures = 0;
  return marks().map((el) => ({ id: el.id || `picture ${pictures += 1}`, top: el.getBoundingClientRect().top + scrollY }));
};
const placeNow = () => {
  const line = scrollY + contentTop();
  const tops = pageTops();
  const above = tops.filter((mark) => mark.top <= line);
  if (!above.length) {
    const first = tops.reduce((a, b) => (b.top < a.top ? b : a), { top: Infinity });
    return scrollY && first.id ? { id: first.id, before: first.top - line } : null;
  }
  const mark = above.reduce((a, b) => (b.top >= a.top ? b : a));
  const next = Math.min(...tops.map((m) => m.top).filter((top) => top > mark.top), document.documentElement.scrollHeight);
  return { id: mark.id, ratio: (line - mark.top) / Math.max(next - mark.top, 1) };
};
const goToPlace = ({ id, ratio, before }) => {
  const tops = pageTops();
  const mark = tops.find((m) => m.id === id);
  if (!mark) return;
  const next = Math.min(...tops.map((m) => m.top).filter((top) => top > mark.top), document.documentElement.scrollHeight);
  const from = before === undefined ? ratio * (next - mark.top) : -before;
  window.scrollTo({ top: mark.top + from - contentTop(), behavior: "instant" });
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
