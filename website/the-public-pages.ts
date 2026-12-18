// THE WEBSITE'S PAGES IN VITE'S BROWSER BUILD (docs/website-spec.md §4),
// from the one list in `src/public-pages.ts`:
//
// - `index.html` gets the two origins and the four `agent:*` meta tags;
// - every other page gets a copy of it at its own `htmlFile`, carrying its
//   own title, description, canonical, Open Graph and Twitter tags,
//   alternate Markdown link, and `modulepreload` tags for its own script,
//   so a visitor fetches that script beside the main bundle;
// - `sitemap.xml` names every public page with an honest `<lastmod>`, read
//   from the git history of the page's own source files.
//
// `tools/write-the-public-pages.ts` then fills each page with its drawn
// HTML and JSON-LD, after the SSR build. Every replacement here must match
// exactly once, or the build stops: a page is never written carrying the
// home page's title or canonical.

import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import type { Plugin, Rollup } from "vite";
import { AGENT_SEARCH_META } from "./src/agent-search.ts";
import { DOCS_URL, SITE_ORIGIN } from "./src/origins.ts";
import { HOME_PAGE, PUBLIC_PAGES, SECONDARY_PUBLIC_PAGES, type PageEntry } from "./src/public-pages.ts";

const WEBSITE_ROOT = fileURLToPath(new URL(".", import.meta.url));
const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll('"', "&quot;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

/** Replaces the one match of `pattern`, or stops the build. */
export function replaceTheOne(
  html: string,
  pattern: RegExp,
  by: string,
  what: string,
): string {
  const found = html.match(new RegExp(pattern.source, "g"))?.length ?? 0;
  if (found !== 1) {
    throw new Error(
      `the-public-pages: the head holds ${found} ${what}, and a page is written only over exactly one`,
    );
  }
  return html.replace(pattern, () => by);
}

function withTheirImports(
  start: string,
  chunks: Map<string, Rollup.OutputChunk>,
): Set<string> {
  const found = new Set<string>();
  const waiting = [start];
  for (let name = waiting.pop(); name !== undefined; name = waiting.pop()) {
    if (found.has(name)) continue;
    found.add(name);
    waiting.push(...(chunks.get(name)?.imports ?? []));
  }
  return found;
}

/** The page's own chunk and what it imports that the home bundle doesn't
 *  already load. A page whose module the build wrote no chunk for stops
 *  the build. */
function scriptsFor(page: PageEntry, bundle: Rollup.OutputBundle): string[] {
  if (!page.module) {
    throw new Error(`the-public-pages: page ${page.path} names no module`);
  }
  const chunks = new Map<string, Rollup.OutputChunk>();
  for (const file of Object.values(bundle)) {
    if (file.type === "chunk") chunks.set(file.fileName, file);
  }
  const source = fileURLToPath(new URL(page.module, import.meta.url));
  const all = [...chunks.values()];
  const own = all.find(
    (chunk) => chunk.isDynamicEntry && chunk.facadeModuleId === source,
  );
  const home = all.find((chunk) => chunk.isEntry);
  if (!own || !home) {
    throw new Error(
      `the-public-pages: no script of its own for ${page.path} (${page.module}), or no main bundle`,
    );
  }
  const loaded = withTheirImports(home.fileName, chunks);
  return [...withTheirImports(own.fileName, chunks)].filter(
    (name) => !loaded.has(name),
  );
}

function headFor(
  homeHtml: string,
  page: PageEntry,
  scripts: string[],
  listed: boolean,
): string {
  const address = `${SITE_ORIGIN}${page.path}`;
  const title = escapeHtml(page.title);
  const description = escapeHtml(page.description);
  let html = homeHtml;
  html = replaceTheOne(html, /<title>[^<]*<\/title>/, `<title>${title}</title>`, "titles");
  html = replaceTheOne(
    html,
    /<meta\s+name="description"\s+content="[^"]*"\s*\/>/,
    `<meta name="description" content="${description}" />`,
    "descriptions",
  );
  for (const [pattern, tag, what] of [
    [/<meta\s+property="og:title"\s+content="[^"]*"\s*\/>/, `<meta property="og:title" content="${title}" />`, "og:title tags"],
    [/<meta\s+property="og:description"\s+content="[^"]*"\s*\/>/, `<meta property="og:description" content="${description}" />`, "og:description tags"],
    [/<meta\s+name="twitter:title"\s+content="[^"]*"\s*\/>/, `<meta name="twitter:title" content="${title}" />`, "twitter:title tags"],
    [/<meta\s+name="twitter:description"\s+content="[^"]*"\s*\/>/, `<meta name="twitter:description" content="${description}" />`, "twitter:description tags"],
  ] as const) {
    html = replaceTheOne(html, pattern, tag, what);
  }
  if (listed) {
    html = replaceTheOne(
      html,
      /<link\s+rel="canonical"\s+href="[^"]*"\s*\/>/,
      `<link rel="canonical" href="${address}" />`,
      "canonicals",
    );
    html = replaceTheOne(
      html,
      /<link\s+rel="alternate"\s+type="text\/markdown"\s+href="[^"]*"\s*\/>/,
      `<link rel="alternate" type="text/markdown" href="${SITE_ORIGIN}${page.markdownPath ?? "/index.md"}" />`,
      "Markdown alternates",
    );
    html = replaceTheOne(
      html,
      /<meta\s+property="og:url"\s+content="[^"]*"\s*\/>/,
      `<meta property="og:url" content="${address}" />`,
      "og:url tags",
    );
  } else {
    html = stripPublicIndexing(html);
  }
  const preloads = scripts.map(
    (name) => `  <link rel="modulepreload" crossorigin href="/${name}">\n  `,
  );
  return replaceTheOne(html, /<\/head>/, `${preloads.join("")}</head>`, "closing heads");
}

/** A page no search engine or agent should index: `noindex, nofollow` in
 *  place of the canonical, and no twin, `og:url` or `agent:*` tags. Used
 *  for the 404 page. */
export function stripPublicIndexing(html: string): string {
  let out = replaceTheOne(
    html,
    /<link\s+rel="canonical"\s+href="[^"]*"\s*\/>/,
    '<meta name="robots" content="noindex, nofollow" />',
    "canonicals",
  );
  out = replaceTheOne(
    out,
    /\n?[ \t]*<link\s+rel="alternate"\s+type="text\/markdown"\s+href="[^"]*"\s*\/>/,
    "",
    "Markdown alternates",
  );
  out = replaceTheOne(
    out,
    /\n?[ \t]*<meta\s+property="og:url"\s+content="[^"]*"\s*\/>/,
    "",
    "og:url tags",
  );
  out = replaceTheOne(out, /\n?[ \t]*<link\s+rel="ard"\s+href="[^"]*"\s*\/>/, "", "ard links");
  out = replaceTheOne(
    out,
    /\n?[ \t]*<script\s+src="\/chrome\/webmcp\.js"\s+defer(?:\s*=\s*"[^"]*")?\s*><\/script>/,
    "",
    "WebMCP script tags",
  );
  const agentTags = /\n?[ \t]*<meta\s+name="agent:[^"]+"\s+content="[^"]*"\s*\/>/g;
  const count = out.match(agentTags)?.length ?? 0;
  if (count !== AGENT_SEARCH_META.length) {
    throw new Error(
      `the-public-pages: expected ${AGENT_SEARCH_META.length} agent:* tags to strip, found ${count}`,
    );
  }
  return out.replace(agentTags, "");
}

function lastModifiedFor(page: PageEntry): string | undefined {
  if (page.sourceFiles.length === 0) return undefined;
  try {
    const out = execFileSync(
      "git",
      ["log", "-1", "--format=%cs", "--", ...page.sourceFiles],
      { cwd: WEBSITE_ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] },
    ).trim();
    return ISO_DATE.test(out) ? out : undefined;
  } catch {
    return undefined;
  }
}

/** `/sitemap.xml`: the one sitemap index for the whole site, naming the
 *  website's own sitemap and the docs' (agent-docs-site-spec §2.0). */
function sitemapIndex(): string {
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">',
    `<sitemap><loc>${SITE_ORIGIN}/sitemap-site.xml</loc></sitemap>`,
    `<sitemap><loc>${DOCS_URL}/sitemap.xml</loc></sitemap>`,
    "</sitemapindex>",
    "",
  ].join("\n");
}

/** `/sitemap-site.xml`: the website's own pages. */
function sitemap(): string {
  const entries = PUBLIC_PAGES.map((page) => {
    const lastmod = lastModifiedFor(page);
    return `<url><loc>${SITE_ORIGIN}${page.path}</loc>${lastmod ? `<lastmod>${lastmod}</lastmod>` : ""}</url>`;
  });
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">',
    ...entries,
    "</urlset>",
    "",
  ].join("\n");
}

export function thePublicPages(): Plugin {
  return {
    name: "the-public-pages",
    apply: (_config, env) => env.command === "build" && !env.isSsrBuild,
    enforce: "post",
    transformIndexHtml(html) {
      const tags = AGENT_SEARCH_META.map(
        (tag) =>
          `<meta name="${escapeHtml(tag.name)}" content="${escapeHtml(tag.content)}" />`,
      ).join("\n    ");
      const withTags = replaceTheOne(
        html,
        /<!-- AGENT_SEARCH_META -->/,
        tags,
        "agent search markers",
      );
      const homeTitle = escapeHtml(HOME_PAGE.title);
      const homeDesc = escapeHtml(HOME_PAGE.description);
      let out = withTags
        .replaceAll("%SITE_ORIGIN%", SITE_ORIGIN)
        .replaceAll("%DOCS_URL%", DOCS_URL);
      out = replaceTheOne(out, /<title>[^<]*<\/title>/, `<title>${homeTitle}</title>`, "titles");
      for (const [pattern, tag, what] of [
        [/<meta\s+name="description"\s+content="[^"]*"\s*\/>/, `<meta name="description" content="${homeDesc}" />`, "descriptions"],
        [/<meta\s+property="og:title"\s+content="[^"]*"\s*\/>/, `<meta property="og:title" content="${homeTitle}" />`, "og:title tags"],
        [/<meta\s+property="og:description"\s+content="[^"]*"\s*\/>/, `<meta property="og:description" content="${homeDesc}" />`, "og:description tags"],
        [/<meta\s+name="twitter:title"\s+content="[^"]*"\s*\/>/, `<meta name="twitter:title" content="${homeTitle}" />`, "twitter:title tags"],
        [/<meta\s+name="twitter:description"\s+content="[^"]*"\s*\/>/, `<meta name="twitter:description" content="${homeDesc}" />`, "twitter:description tags"],
      ] as const) {
        out = replaceTheOne(out, pattern, tag, what);
      }
      return out;
    },
    generateBundle(_options, bundle) {
      const home = bundle["index.html"];
      if (home?.type !== "asset" || typeof home.source !== "string") {
        throw new Error("the-public-pages: the build wrote no index.html");
      }
      for (const page of SECONDARY_PUBLIC_PAGES) {
        this.emitFile({
          type: "asset",
          fileName: page.htmlFile,
          source: headFor(home.source, page, scriptsFor(page, bundle), true),
        });
      }
      this.emitFile({ type: "asset", fileName: "sitemap-site.xml", source: sitemap() });
      this.emitFile({ type: "asset", fileName: "sitemap.xml", source: sitemapIndex() });
    },
  };
}
