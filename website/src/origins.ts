// THE TWO ORIGINS THE WEBSITE NAMES, read at build time, as the docs build
// reads them (open/docs-site/site.config.mjs).
//
// The apex serves both the API and this website, so the site's origin is
// `BBA_API_ORIGIN`; the docs are at `BBA_DOCS_ORIGIN`. A deploy build sets
// both to the real origins. Unset, a build is a local one and links only
// local addresses (founder, 13 December: "local should be local"):
// - the site's origin is the preview's, `vite preview` on 127.0.0.1:4174,
//   which serves the built pages and passes the API's paths to the standing
//   local deploy (`vite.config.ts`), so one local origin answers both, as
//   the apex does in production. This holds until the standing deploy
//   serves the site itself (`--site-dir`, website-spec §9).
// - the docs are the standing local deploy's. `tools/check-the-build.ts` fails a local build that
// names the production domain, and a deploy build that names a local one.
//
// The build tools read `process.env` directly. In the browser and SSR
// bundles, `vite.config.ts` replaces each `process.env.*` expression below
// with the value it read, so every bundle carries the same two origins.

function strip(origin: string): string {
  return origin.trim().replace(/\/+$/, "");
}

export const LOCAL_SITE_ORIGIN = "http://127.0.0.1:4174";
/** The standing local deploy, whose API the preview passes paths to. */
export const LOCAL_API_UPSTREAM = "http://127.0.0.1:18480";
export const LOCAL_DOCS_ORIGIN = "http://docs.localhost:18480";

export const SITE_ORIGIN: string = strip(
  process.env.BBA_API_ORIGIN || LOCAL_SITE_ORIGIN,
);

export const DOCS_ORIGIN: string = strip(
  process.env.BBA_DOCS_ORIGIN || LOCAL_DOCS_ORIGIN,
);
