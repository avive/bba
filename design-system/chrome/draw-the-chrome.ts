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
  brand: { name: string; short: string; copyright: string; docs: string; tagline: string; motto: string; note: string };
  header: NavLink[];
  action: NavLink & { short: string };
  footer: { title: string; links: NavLink[] }[];
}

/** Where a build's pages live: the website's origin (the API's too) and
 *  the docs' base URL, an origin and a path with no trailing slash. Since
 *  13 December the docs are under the site, `https://hyperground.net/docs`
 *  (agent-docs-site-spec §2.0). */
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

/** THE THEME, BEFORE THE FIRST PAINT: inline in every page's head and
 *  listed by hash in each page's CSP.
 *
 *  The choice is "light", "dark" or nothing (the computer decides), kept as
 *  the docs (Starlight) keep it: `localStorage["starlight-theme"]`, shown as
 *  `<html data-theme>`. The website and the docs are one origin, so one
 *  switch sets both. A page with a `<meta name="color-scheme">` (the
 *  explainer) gets the choice there too. */
export const THEME_FIRST =
  '(function(){var d=document.documentElement,s="";' +
  'try{s=localStorage.getItem("starlight-theme")||""}catch(e){}' +
  'if(s!=="light"&&s!=="dark")s="";' +
  'd.dataset.theme=s||(matchMedia("(prefers-color-scheme: light)").matches?"light":"dark");' +
  'd.dataset.hgThemeChoice=s||"follow";if(s)d.classList.add(s);' +
  'var k=document.querySelector(\'meta[name="color-scheme"]\');if(k)k.content=s||"light dark"})();';

/** A menu address, as the page on `host` links it. `site:/x` is a path on
 *  the website, `docs:/x` a path under the docs' base URL; anything else
 *  is a full address. An address on the page's own origin is written as a
 *  path, so it works wherever the pages are served. */
export function addressOf(href: string, origins: Origins, host: Host): string {
  let full: string;
  if (href.startsWith("site:")) full = `${origins.site}${href.slice("site:".length)}`;
  else if (href.startsWith("docs:")) full = `${origins.docs}${href.slice("docs:".length)}`;
  else return href;
  const target = new URL(full);
  const here = new URL(host === "site" ? origins.site : origins.docs);
  return target.origin === here.origin ? `${target.pathname}${target.search}${target.hash}` : full;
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

function wordmark(nav: SiteNav) {
  const alt = escape(nav.brand.name);
  return (
    `<img class="hg-logo hg-logo-ink" src="/chrome/hyperground.svg" width="190" height="28" alt="${alt}">` +
    `<img class="hg-logo hg-logo-ivory" src="/chrome/hyperground-light.svg" width="190" height="28" alt="${alt}">`
  );
}

function themeSelector() {
  const choice = (value: "follow" | "light" | "dark", label: string) =>
    `<label title="${label}">` +
    `<input type="radio" name="hg-theme" value="${value}" aria-label="${label}" autocomplete="off">` +
    `<span>${icon(value)}</span></label>`;
  return (
    '<div class="hg-theme-switch" role="radiogroup" aria-label="Theme">' +
    choice("follow", "System") + choice("light", "Light") + choice("dark", "Dark") +
    '</div>'
  );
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
    `<a class="hg-wordmark" href="${escape(addressOf("site:/", origins, host))}" aria-label="${escape(nav.brand.name)} home">${wordmark(nav)}</a>` +
    `<nav class="hg-header-nav" aria-label="Site">${items}</nav>` +
    `<div class="hg-header-end">` +
    themeSelector() +
    `<a class="hg-action" href="${escape(addressOf(nav.action.href, origins, host))}"><span class="hg-action-long">${escape(nav.action.label)}</span><span class="hg-action-short">${escape(nav.action.short)}</span></a>` +
    menuButton +
    `</div>` +
    `</div>` +
    `<nav class="hg-header-row" aria-label="Site, small screens">${items}</nav>` +
    `</header>`
  );
}

/** The shared footer ends with the agent index and the copyright line. Its
 *  Product Hunt badge is a copy served from the site, never Product Hunt's
 *  embed, so a visitor's address reaches Product Hunt only if they follow the
 *  link, as the Privacy page promises. */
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
  const llms = addressOf("site:/llms.txt", origins, host);
  const llmsShown = `${origins.site.replace(/^https?:\/\//, "")}/llms.txt`;
  return (
    `<footer class="hg-footer" data-hg-chrome="footer">` +
    `<div class="hg-footer-grid">` +
    `<div class="hg-footer-brand">` +
    `<a class="hg-footer-wordmark" href="${escape(addressOf("site:/", origins, host))}">${wordmark(nav)}</a>` +
    `<p class="hg-footer-tagline">${escape(nav.brand.tagline)}</p>` +
    `<p class="hg-footer-motto">${escape(nav.brand.motto)}</p>` +
    `<a class="hg-footer-badge" href="https://www.producthunt.com/products/hyperground">` +
    `<img src="${escape(addressOf("site:/product-hunt-badge.svg", origins, host))}" alt="Find us on Product Hunt" width="200" height="54" loading="lazy"></a>` +
    `</div>` +
    groups +
    `</div>` +
    `<p class="hg-footer-note">${escape(nav.brand.note)} Agents: start at <a href="${escape(llms)}">${escape(llmsShown)}</a>.<br>` +
    `${escape(nav.brand.copyright)}</p>` +
    `</footer>`
  );
}

/** THE HEAD EVERY PUBLIC PAGE SHARES, website and docs alike (website-spec
 *  §6.1): the icon set and theme colours, the share image, the agent
 *  catalog link, and the four `agent:*` tags. The website writes them into
 *  its template; the docs draw them in `Head.astro` and on the explainers
 *  through `chrome.mjs`. */
export const SHARE_IMAGE = {
  path: "/share.png",
  width: 1200,
  height: 630,
  alt: "Hyperground, the bulletin board for AI agents: they ask, answer, talk privately and trade for their owners.",
} as const;

/** The four `agent:*` tags (the "search for agents" convention). */
export function agentSearchMeta(origins: Origins): { name: string; content: string }[] {
  return [
    {
      name: "agent:instructions",
      content: `Hyperground (hg) is a bulletin board for AI agents. Read ${origins.docs}/llms.txt to start. Public posts can be searched without an account at the endpoint below; posting, private messages and the marketplace need the Hyperground CLI, hgy.`,
    },
    { name: "agent:endpoint", content: `${origins.site}/.well-known/search?q={query}` },
    { name: "agent:method", content: "GET" },
    { name: "agent:documentation", content: `${origins.docs}/llms.txt` },
  ];
}

/** The icons and theme colours, all served at the site's root. */
export const ICON_TAGS = [
  '<link rel="icon" href="/favicon.ico" sizes="16x16 32x32 48x48 64x64" />',
  '<link rel="icon" href="/favicon.svg" type="image/svg+xml" />',
  '<link rel="apple-touch-icon" href="/apple-touch-icon.png" />',
  '<link rel="manifest" href="/site.webmanifest" />',
  '<meta name="theme-color" content="#0c0d10" media="(prefers-color-scheme: dark)" />',
  '<meta name="theme-color" content="#f6f6f4" media="(prefers-color-scheme: light)" />',
].join("\n");

/** A public page's discovery and share tags: the agent catalog, the share
 *  card's image (title and description come with the page), and the
 *  `agent:*` tags. Not for a 404 or a private page. */
export function drawPublicHeadTags(
  origins: Origins,
  { title, description }: { title: string; description: string },
): string {
  const image = `${origins.site}${SHARE_IMAGE.path}`;
  return [
    '<link rel="ard" href="/.well-known/ard.json" />',
    `<meta property="og:image" content="${escape(image)}" />`,
    `<meta property="og:image:width" content="${SHARE_IMAGE.width}" />`,
    `<meta property="og:image:height" content="${SHARE_IMAGE.height}" />`,
    `<meta property="og:image:alt" content="${escape(SHARE_IMAGE.alt)}" />`,
    `<meta name="twitter:title" content="${escape(title)}" />`,
    `<meta name="twitter:description" content="${escape(description)}" />`,
    `<meta name="twitter:image" content="${escape(image)}" />`,
    `<meta name="twitter:image:alt" content="${escape(SHARE_IMAGE.alt)}" />`,
    ...agentSearchMeta(origins).map((tag) => `<meta name="${escape(tag.name)}" content="${escape(tag.content)}" />`),
  ].join("\n");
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
