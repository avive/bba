// WHERE THE WEBSITE'S PAGES AND THE DOCS LIVE, read at build time, as the
// docs build reads them (open/docs-site/site.config.mjs).
//
// One site since 13 December (agent-docs-site-spec §2.0): the apex serves
// the API, this website at `/` and the docs under `/docs`.
// - `BBA_API_ORIGIN` is the site's origin (the API's too).
// - `BBA_DOCS_URL` is the docs' base URL, an origin and a path, normally
//   the site's origin plus `/docs`. `BBA_DOCS_ORIGIN` is read as a fallback
//   while the standing deploy's build moves over.
// Unset, a build is a local one and links only local addresses (founder,
// 13 December: "local should be local"): the standing local deploy,
// `http://127.0.0.1:18480` and `http://127.0.0.1:18480/docs`.
// `tools/check-the-build.ts` fails a local build that names the production
// domain, a deploy build that names a local one, and docs off the site's
// origin.
//
// The build tools read `process.env` directly. In the browser and SSR
// bundles, `vite.config.ts` replaces each `process.env.*` expression below
// with the value it read, so every bundle carries the same two addresses.

function strip(origin: string): string {
  return origin.trim().replace(/\/+$/, "");
}

/** The standing local deploy, which serves the site, the docs and the API. */
export const LOCAL_SITE_ORIGIN = "http://127.0.0.1:18480";
/** Where `vite preview` (127.0.0.1:4174) passes the paths it doesn't have. */
export const LOCAL_API_UPSTREAM = LOCAL_SITE_ORIGIN;
export const LOCAL_DOCS_URL = `${LOCAL_SITE_ORIGIN}/docs`;

export const SITE_ORIGIN: string = strip(
  process.env.BBA_API_ORIGIN || LOCAL_SITE_ORIGIN,
);

export const DOCS_URL: string = strip(
  process.env.BBA_DOCS_URL || process.env.BBA_DOCS_ORIGIN || LOCAL_DOCS_URL,
);

/** A local build: the site's origin is plain-http loopback (the standing
 *  local deploy, or no setting at all). It is never deployed. The same
 *  test as the docs build's (site.config.mjs) and build-site.mjs's. */
export const IS_LOCAL_BUILD: boolean = /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]|[a-z0-9-]+\.localhost)(:\d+)?$/.test(SITE_ORIGIN);
