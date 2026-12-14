// THE SHARED CHROME'S BEHAVIOUR, on every Hyperground page: the theme
// switch, the header's menu button, and the contents' current section
// (docs/website-spec.md §5). Markup: `draw-the-chrome.ts`. Look:
// `chrome.css`. Loaded with `defer` from `/chrome/chrome.js` on each host.
//
// The theme is kept as `THEME_FIRST` reads it: `localStorage
// ["starlight-theme"]` ("light", "dark", or "" for the computer's). The
// website and the docs are one origin, so one switch sets both. No cookie.

(function initializeChrome() {
  // Vite dev starts with an empty React root. The production site and
  // docs arrive pre-rendered and can bind their controls immediately.
  const app = document.getElementById("bba");
  if (app && !app.firstElementChild) {
    const mount = new MutationObserver(() => {
      if (!app.firstElementChild) return;
      mount.disconnect();
      initializeChrome();
    });
    mount.observe(app, { childList: true });
    return;
  }
  const root = document.documentElement;
  const KEY = "starlight-theme";
  const selectors = document.querySelectorAll(".hg-theme-switch select");
  const systemLight = window.matchMedia("(prefers-color-scheme: light)");

  function choiceNow() {
    const choice = root.dataset.hgThemeChoice;
    return choice === "light" || choice === "dark" ? choice : "follow";
  }

  function show(choice) {
    root.dataset.hgThemeChoice = choice;
    root.dataset.theme = choice === "follow" ? (systemLight.matches ? "light" : "dark") : choice;
    root.classList.remove("light", "dark");
    if (choice !== "follow") root.classList.add(choice);
    const scheme = document.querySelector('meta[name="color-scheme"]');
    if (scheme) scheme.setAttribute("content", choice === "follow" ? "light dark" : choice);
    for (const selector of selectors) {
      selector.value = choice;
      selector.title = "Theme: " + (selector.selectedOptions[0]?.text ?? "System");
    }
  }

  function keep(choice) {
    const value = choice === "follow" ? "" : choice;
    try {
      localStorage.setItem(KEY, value);
    } catch {
      // A browser that won't remember still shows the choice for this visit.
    }
  }

  show(choiceNow());
  for (const selector of selectors) {
    selector.addEventListener("change", () => {
      keep(selector.value);
      show(selector.value);
    });
  }
  systemLight.addEventListener("change", () => {
    if (choiceNow() === "follow") show("follow");
  });
  // Another tab of the same host changed it.
  window.addEventListener("storage", (event) => {
    if (event.key !== KEY && event.key !== null) return;
    show(event.newValue === "light" || event.newValue === "dark" ? event.newValue : "follow");
  });

  // THE MENU BUTTON opens the contents as a drawer on a phone.
  const toggle = document.querySelector(".hg-menu-toggle");
  const contents = document.getElementById("hg-contents");
  function setOpen(open) {
    if (open) root.dataset.hgMenuOpen = "";
    else delete root.dataset.hgMenuOpen;
    if (toggle) toggle.setAttribute("aria-expanded", String(open));
  }
  if (toggle && contents) {
    toggle.addEventListener("click", () => setOpen(!("hgMenuOpen" in root.dataset)));
    contents.addEventListener("click", (event) => {
      if (event.target instanceof Element && event.target.closest("a")) setOpen(false);
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && "hgMenuOpen" in root.dataset) {
        setOpen(false);
        toggle.focus();
      }
    });
    window.matchMedia("(min-width: 50rem)").addEventListener("change", () => setOpen(false));
  }

  // THE SECTION BEING READ is the last one whose top has passed a line just
  // under the header.
  // The contents of a long page, or a docs page's sections nested in its sidebar.
  const links = [...document.querySelectorAll('.hg-contents-list a[href^="#"], .hg-page-sections a[href^="#"]')];
  const targets = links
    .map((link) => [link, document.getElementById(decodeURIComponent(link.getAttribute("href").slice(1)))])
    .filter(([, target]) => target);
  function whereAreWe() {
    const header = document.querySelector(".hg-header");
    const line = (header ? header.getBoundingClientRect().height : 64) + 24;
    let current = targets.length ? targets[0][0] : null;
    for (const [link, target] of targets) {
      if (target.getBoundingClientRect().top <= line) current = link;
    }
    // At the very bottom, the last section is the one being read.
    if (window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2 && targets.length) {
      current = targets[targets.length - 1][0];
    }
    for (const [link] of targets) {
      if (link === current) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    }
  }
  if (targets.length) {
    whereAreWe();
    window.addEventListener("scroll", whereAreWe, { passive: true });
    window.addEventListener("resize", whereAreWe, { passive: true });
  }

  root.dataset.hgChromeReady = "";
})();
