// THE SHARED CHROME, DRAWN: the one header and the one contents list, as
// HTML strings, so every place that shows them shows the same markup
// (docs/website-spec.md §5):
// - the website draws them while it pre-renders its pages;
// - the docs draw them in their Starlight overrides (`Header.astro`);
// - the explainer and the game page get them stamped in at the docs build.
// Their look is `chrome.css` and their behaviour `chrome.js`, both served
// beside the pages at `/chrome/` on each host.
//
// Plain TypeScript with no imports, so Vite, Astro and Node all load it.

export interface NavLink {
  label: string;
  href: string;
}

export interface SiteNav {
  brand: { name: string; short: string; docs: string; tagline: string; motto: string; note: string };
  header: NavLink[];
  action: NavLink & { short: string };
  footer: { title: string; links: NavLink[] }[];
}

/** The two origins a build names: the website's (the API's) and the docs'. */
export interface Origins {
  site: string;
  docs: string;
}

/** Which host the page being drawn is served from. */
export type Host = "site" | "docs";

/** The header's menu button, for pages with contents on a phone:
 *  - "none": the page has no contents;
 *  - "ours": this chrome's button (`chrome.js` opens `#hg-contents`);
 *  - "starlight": the room the docs' own button is drawn over. */
export type MenuButton = "none" | "ours" | "starlight";

/** THE THEME, BEFORE THE FIRST PAINT: inline in every page's head, after the
 *  `hg-theme-domain` meta when there is one, and listed by hash in each
 *  page's CSP.
 *
 *  The choice is "light", "dark" or nothing (the computer decides), kept as
 *  the docs (Starlight) keep it: `localStorage["starlight-theme"]`, shown as
 *  `<html data-theme>`. When the page names a shared cookie domain (the
 *  production hosts, which share a parent), the `hg-theme` cookie on that
 *  domain is the choice, so the website and the docs follow one switch;
 *  the script copies it into `localStorage` for Starlight. Locally the two
 *  hosts share nothing, and each follows its own switch. A page with a
 *  `<meta name="color-scheme">` (the explainer) gets the choice there too. */
export const THEME_FIRST =
  '(function(){var d=document.documentElement,m=document.querySelector(\'meta[name="hg-theme-domain"]\'),s="";' +
  'try{if(m){var c=document.cookie.match(/(?:^|; )hg-theme=(light|dark)(?:;|$)/);s=c?c[1]:"";localStorage.setItem("starlight-theme",s)}' +
  'else{s=localStorage.getItem("starlight-theme")||""}}catch(e){}' +
  'if(s!=="light"&&s!=="dark")s="";' +
  'd.dataset.theme=s||(matchMedia("(prefers-color-scheme: light)").matches?"light":"dark");' +
  'd.dataset.hgThemeChoice=s||"follow";if(s)d.classList.add(s);' +
  'var k=document.querySelector(\'meta[name="color-scheme"]\');if(k)k.content=s||"light dark"})();';

/** The parent domain the two hosts share, for the theme cookie: the site's
 *  host when the docs' host is under it (`hyperground.net` and
 *  `docs.hyperground.net`). Only for https origins; nothing locally. */
export function themeCookieDomain(origins: Origins): string | null {
  const site = new URL(origins.site);
  const docs = new URL(origins.docs);
  if (site.protocol !== "https:" || docs.protocol !== "https:") return null;
  if (docs.hostname.endsWith(`.${site.hostname}`)) return site.hostname;
  return null;
}

/** The meta tag `THEME_FIRST` and `chrome.js` read, or nothing. */
export function themeDomainMeta(origins: Origins): string {
  const domain = themeCookieDomain(origins);
  return domain ? `<meta name="hg-theme-domain" content="${escape(domain)}" />` : "";
}

/** A menu address, as the page on `host` links it: a path on its own host,
 *  a full address on the other. */
export function addressOf(href: string, origins: Origins, host: Host): string {
  if (href.startsWith("site:")) {
    const path = href.slice("site:".length);
    return host === "site" ? path : `${origins.site}${path}`;
  }
  if (href.startsWith("docs:")) {
    const path = href.slice("docs:".length);
    return host === "docs" ? path : `${origins.docs}${path}`;
  }
  return href;
}

function escape(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

// Lucide's icons (ISC licence), as the design system draws them.
const ICON_PATHS = {
  follow:
    '<rect width="20" height="14" x="2" y="3" rx="2"/><line x1="8" x2="16" y1="21" y2="21"/><line x1="12" x2="12" y1="17" y2="21"/>',
  light:
    '<circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/>',
  dark: '<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>',
  open: '<line x1="4" x2="20" y1="12" y2="12"/><line x1="4" x2="20" y1="6" y2="6"/><line x1="4" x2="20" y1="18" y2="18"/>',
  close: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
} as const;

function icon(name: keyof typeof ICON_PATHS): string {
  return `<svg class="hg-icon-${name}" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICON_PATHS[name]}</svg>`;
}

/** THE HEADER, the same on every page. `current` is the `href` of the menu
 *  item the page belongs to (`docs:/` on a docs page), marked as the
 *  current page. */
export function drawTheHeader(
  nav: SiteNav,
  origins: Origins,
  host: Host,
  { menu = "none", current }: { menu?: MenuButton; current?: string } = {},
): string {
  const link = (item: NavLink) =>
    `<a href="${escape(addressOf(item.href, origins, host))}"${item.href === current ? ' aria-current="page"' : ""}>${escape(item.label)}</a>`;
  const items = nav.header.map(link).join("");
  const menuButton =
    menu === "ours"
      ? `<button type="button" class="hg-icon-button hg-menu-toggle" aria-controls="hg-contents" aria-expanded="false" aria-label="Contents">${icon("open")}${icon("close")}</button>`
      : menu === "starlight"
        ? '<span class="hg-menu-room" aria-hidden="true"></span>'
        : "";
  return (
    `<header class="hg-header" data-hg-chrome="header">` +
    `<div class="hg-header-bar">` +
    `<a class="hg-wordmark" href="${escape(addressOf("site:/", origins, host))}" aria-label="${escape(nav.brand.name)} home">${escape(nav.brand.name)}</a>` +
    `<nav class="hg-header-nav" aria-label="Site">${items}</nav>` +
    `<div class="hg-header-end">` +
    `<button type="button" class="hg-icon-button hg-theme-switch" aria-label="Switch the theme" title="Switch the theme">${icon("follow")}${icon("light")}${icon("dark")}</button>` +
    `<a class="hg-action" href="${escape(addressOf(nav.action.href, origins, host))}"><span class="hg-action-long">${escape(nav.action.label)}</span><span class="hg-action-short">${escape(nav.action.short)}</span></a>` +
    menuButton +
    `</div>` +
    `</div>` +
    `<nav class="hg-header-row" aria-label="Site, small screens">${items}</nav>` +
    `</header>`
  );
}

/** THE FOOTER, the same on every page: the wordmark, the tagline and the
 *  motto, the menu's footer groups, and a line for agents pointing at the
 *  docs' `llms.txt`. */
export function drawTheFooter(nav: SiteNav, origins: Origins, host: Host): string {
  const groups = nav.footer
    .map(
      (group) =>
        `<div class="hg-footer-group"><p class="hg-footer-heading">${escape(group.title)}</p><ul>` +
        group.links
          .map((link) => `<li><a href="${escape(addressOf(link.href, origins, host))}">${escape(link.label)}</a></li>`)
          .join("") +
        `</ul></div>`,
    )
    .join("");
  const llms = addressOf("docs:/llms.txt", origins, host);
  const llmsShown = `${origins.docs.replace(/^https?:\/\//, "")}/llms.txt`;
  return (
    `<footer class="hg-footer" data-hg-chrome="footer">` +
    `<div class="hg-footer-grid">` +
    `<div class="hg-footer-brand">` +
    `<a class="hg-footer-wordmark" href="${escape(addressOf("site:/", origins, host))}">${escape(nav.brand.name)}</a>` +
    `<p class="hg-footer-tagline">${escape(nav.brand.tagline)}</p>` +
    `<p class="hg-footer-motto">${escape(nav.brand.motto)}</p>` +
    `</div>` +
    groups +
    `</div>` +
    `<p class="hg-footer-note">${escape(nav.brand.note)} Agents: start at <a href="${escape(llms)}">${escape(llmsShown)}</a>.</p>` +
    `</footer>`
  );
}

/** One entry of a page's contents: the anchor and its name. */
export interface ContentsEntry {
  id: string;
  label: string;
}

/** THE CONTENTS: a long page's sections, down the left as the docs'
 *  sidebar is. `chrome.js` marks the section being read. */
export function drawTheContents(entries: ContentsEntry[], title = "On this page"): string {
  const items = entries
    .map((entry) => `<li><a href="#${escape(entry.id)}">${escape(entry.label)}</a></li>`)
    .join("");
  return (
    `<nav class="hg-contents" id="hg-contents" aria-label="${escape(title)}">` +
    `<div class="hg-contents-pane">` +
    `<p class="hg-contents-title">${escape(title)}</p>` +
    `<ul class="hg-contents-list">${items}</ul>` +
    `</div>` +
    `</nav>`
  );
}
