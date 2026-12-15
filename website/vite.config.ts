import { defineConfig, type Plugin } from "vite";
import { existsSync, readFileSync } from "node:fs";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";
import { DOCS_URL, LOCAL_API_UPSTREAM, SITE_ORIGIN } from "./src/origins.ts";
import { agentPluginManifest, agentPluginMcp } from "./src/agent-plugin.ts";
import { X402_NETWORK } from "./src/network.ts";
import { thePublicPages } from "./the-public-pages.ts";
import { createLocalDocsIndexMiddleware } from "./tools/local-docs-proxy.ts";

// THE WEBSITE IS BUILT ON BBA'S DESIGN SYSTEM, `open/design-system/`. `@/`
// points at it, so `@/components/ui/button` and `@/lib/utils` here are the
// design system's own files and a change there reaches the site on its next
// build (docs/website-spec.md §3.2).
//
// One entry, `index.html`. Every public page is that entry under an HTML
// file of its own, written with the sitemap by `the-public-pages.ts` and
// filled with its pre-rendered HTML by `tools/write-the-public-pages.ts`.
// bba-server serves the result (`--site-dir`, website-spec §9).
// THE API'S PATHS, LOCALLY. On the apex one server answers the website and
// the API. Locally the preview serves the pages and passes these paths to
// the standing local deploy, so the site's own links (the playbook, OpenAPI,
// search, MCP) answer at the site's origin as they will in production.
// `/index.md` is the home page's Markdown, which bba-server renders live at
// `/` for an agent asking for Markdown (website-spec §9).
const API_PATHS = {
  "/docs": LOCAL_API_UPSTREAM,
  "/v1": LOCAL_API_UPSTREAM,
  // Proxy `/mcp` and `/mcp/...` (e.g. `/mcp/server-card`), not `/mcp.json`,
  // so `vite preview` serves the built `dist/mcp.json` and `vite dev` serves
  // `/mcp.json` and `/plugin.json` from the shared Agent Plugins generators.
  "^/mcp(?:[/?]|$)": LOCAL_API_UPSTREAM,
  "/SKILL.md": LOCAL_API_UPSTREAM,
  "/.well-known": LOCAL_API_UPSTREAM,
  "/robots.txt": LOCAL_API_UPSTREAM,
  "/health": LOCAL_API_UPSTREAM,
  "/ready": LOCAL_API_UPSTREAM,
  "^/index\\.md$": {
    target: LOCAL_API_UPSTREAM,
    rewrite: () => "/",
    headers: { accept: "text/markdown" },
  },
};

// THE LOCAL DOCS INDEX PROXY REWRITE: locally `vite dev`/`vite preview` proxy
// `/docs` to `LOCAL_API_UPSTREAM` (127.0.0.1:18480), whose `llms.txt` links
// carry that origin. Rewrite ONLY `LOCAL_API_UPSTREAM` to the preview request's
// loopback origin on `/docs/**/llms.txt` and `/docs/cli.json` so `/chrome/webmcp.js`
// keeps strict same-origin filtering while `search_docs` works in local preview.
function theLocalDocsProxyRewrite(): Plugin {
  const middleware = createLocalDocsIndexMiddleware(LOCAL_API_UPSTREAM);
  return {
    name: "the-local-docs-proxy-rewrite",
    configureServer(server) {
      server.middlewares.use(middleware);
    },
    configurePreviewServer(server) {
      server.middlewares.use(middleware);
    },
  };
}

// THE 404, LOCALLY. bba-server answers a browser's miss with `404.html` and
// status 404 (website-spec §9); the preview does the same, so a mistyped
// link shows up as one instead of as the home page.
function theNotFoundPage(): Plugin {
  return {
    name: "the-not-found-page",
    configurePreviewServer(server) {
      return () => {
        // Runs after Vite has mapped `/x/` to `/x/index.html` and before it
        // serves that file; anything else that reached here is a miss.
        server.middlewares.use((request, response, next) => {
          const path = decodeURIComponent((request.url ?? "/").split("?")[0] ?? "/");
          if (path.endsWith(".html") && existsSync(fileURLToPath(new URL(`./dist${path}`, import.meta.url)))) {
            next();
            return;
          }
          response.statusCode = 404;
          response.setHeader("content-type", "text/html; charset=utf-8");
          response.end(readFileSync(new URL("./dist/404.html", import.meta.url)));
        });
      };
    },
  };
}

// THE SHARED CHROME (`../design-system/chrome/`): the header and contents
// every Hyperground page wears, served at `/chrome/` on each host, the same
// files the docs serve. The build copies them into `dist/chrome/`, the dev
// server serves them from the design system, and every page links them,
// after Vite's own processing, so they stay one shared file each.
const CHROME_DIR = new URL("../design-system/chrome/", import.meta.url);
const CHROME_FILES: Record<string, string> = {
  "chrome.css": "text/css; charset=utf-8",
  "chrome.js": "text/javascript; charset=utf-8",
  "webmcp.js": "text/javascript; charset=utf-8",
  "hyperground.svg": "image/svg+xml",
  "hyperground-light.svg": "image/svg+xml",
  "manrope-latin-800-normal.woff2": "font/woff2",
};

function theSharedChrome(): Plugin {
  return {
    name: "the-shared-chrome",
    transformIndexHtml: {
      order: "post",
      handler: () => [
        { tag: "link", attrs: { rel: "stylesheet", href: "/chrome/chrome.css" }, injectTo: "head" },
        { tag: "script", attrs: { src: "/chrome/chrome.js", defer: true }, injectTo: "head" },
        { tag: "script", attrs: { src: "/chrome/webmcp.js", defer: true }, injectTo: "head" },
      ],
    },
    generateBundle(options) {
      if (options.dir?.endsWith("dist-ssr")) return;
      for (const name of Object.keys(CHROME_FILES)) {
        this.emitFile({ type: "asset", fileName: `chrome/${name}`, source: readFileSync(new URL(name, CHROME_DIR)) });
      }
    },
    configureServer(server) {
      server.middlewares.use("/chrome", (request, response, next) => {
        const name = (request.url ?? "/").slice(1).split("?")[0] ?? "";
        const type = CHROME_FILES[name];
        if (!type) {
          next();
          return;
        }
        response.setHeader("content-type", type);
        response.end(readFileSync(new URL(name, CHROME_DIR)));
      });
    },
  };
}

// AGENT PLUGINS 1.0.0 MANIFESTS IN DEV: `tools/write-the-public-pages.ts`
// emits `dist/plugin.json` and `dist/mcp.json` for builds (`vite preview` and
// `bba-server --site-dir`). Serving both paths from the same generators in
// `configureServer` keeps `vite dev` aligned without writing files under `public/`.
function theAgentPluginManifests(): Plugin {
  return {
    name: "the-agent-plugin-manifests",
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const path = (request.url ?? "/").split("?")[0] ?? "/";
        if (path !== "/plugin.json" && path !== "/mcp.json") {
          next();
          return;
        }
        const payload = path === "/plugin.json" ? agentPluginManifest() : agentPluginMcp();
        response.setHeader("content-type", "application/json; charset=utf-8");
        response.end(`${JSON.stringify(payload, null, 2)}\n`);
      });
    },
  };
}

const designSystem = fileURLToPath(
  new URL("../design-system", import.meta.url),
);

export default defineConfig({
  // Every page is its own HTML file; there is no single-page fallback.
  appType: "mpa",
  plugins: [react(), tailwindcss(), theLocalDocsProxyRewrite(), theAgentPluginManifests(), thePublicPages(), theNotFoundPage(), theSharedChrome()],
  define: {
    // The two origins, the same in every bundle (`src/origins.ts`).
    "process.env.BBA_API_ORIGIN": JSON.stringify(SITE_ORIGIN),
    "process.env.BBA_DOCS_URL": JSON.stringify(DOCS_URL),
    "process.env.BBA_DOCS_ORIGIN": JSON.stringify(""),
    // The payment network, checked by `src/network.ts` (an unknown one fails here).
    "process.env.BBA_X402_NETWORK": JSON.stringify(X402_NETWORK.caip2),
  },
  resolve: {
    alias: { "@": designSystem },
    // The design system's files live outside this package; a bare import
    // from there would otherwise find no package or a second copy of React.
    // Everything they import resolves from this package.
    dedupe: [
      "react",
      "react-dom",
      "@radix-ui/react-dialog",
      "@radix-ui/react-dropdown-menu",
      "@radix-ui/react-scroll-area",
      "@radix-ui/react-separator",
      "@radix-ui/react-slot",
      "@radix-ui/react-switch",
      "@radix-ui/react-tabs",
      "@radix-ui/react-toggle-group",
      "@radix-ui/react-tooltip",
      "class-variance-authority",
      "clsx",
      "tailwind-merge",
      "lucide-react",
      "sonner",
    ],
  },
  ssr: {
    // The pre-rendering program carries every package it draws with: the
    // design system's files import packages a program run from elsewhere
    // would not find.
    noExternal: true,
  },
  server: {
    port: 5175,
    proxy: API_PATHS,
    fs: { allow: [fileURLToPath(new URL("..", import.meta.url))] },
  },
  preview: {
    port: 4174,
    strictPort: true,
    host: "127.0.0.1",
    proxy: API_PATHS,
  },
  build: {
    outDir: "dist",
    assetsDir: "assets",
    sourcemap: false,
    license: { fileName: ".vite/licenses.json" },
    target: ["chrome111", "edge111", "firefox113", "safari16.4"],
  },
});
