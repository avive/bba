// A `.br` (top quality) for every compressible text file in a build, so
// bba-server serves Brotli directly and decompresses/gzips on the fly for
// non-`br` clients (docs/website-spec.md §9, docs/agent-docs-site-spec.md §6).
//
//   node tools/compress-the-build.ts [dir] [--strip-raw]
//
// The directory defaults to the website's `dist/`; `npm run build:site` runs
// it over the merged `site-dist/` with `--strip-raw` so the shipped bundle
// holds ONLY `.br` for every compressible text file (no raw copy and no `.gz`
// copy). `.well-known/` and `docs/_astro/` are included; `.vite/`, hidden
// OS dot-files, and the three root server manifests (`_pages.json`,
// `_csp.json`, `_redirects.json`, which are read and never served) stay raw.
// Any stale `.gz` file encountered is removed.

import { existsSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, constants } from "node:zlib";

const args = process.argv.slice(2);
const STRIP_RAW = args.includes("--strip-raw");
const dirArg = args.find((arg) => !arg.startsWith("-"));
const DIST = dirArg ? resolve(dirArg) : fileURLToPath(new URL("../dist", import.meta.url));
const TEXT = new Set([".html", ".js", ".css", ".svg", ".json", ".xml", ".txt", ".md", ".webmanifest"]);
const ROOT_MANIFESTS = new Set(["_pages.json", "_csp.json", "_redirects.json"]);

let count = 0;
let kept = 0;
let stripped = 0;
let removedGz = 0;

function fresh(copy: string, sourceTime: number): boolean {
  return existsSync(copy) && statSync(copy).mtimeMs >= sourceTime;
}

function walk(dir: string, relDir: string): void {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    const stat = statSync(path);
    if (stat.isDirectory()) {
      // Skip build metadata / hidden dot-directories (e.g. `.vite`), but walk `.well-known`
      // and `docs/_astro` so their served text assets are brotli-compressed too.
      if (name.startsWith(".") && name !== ".well-known") continue;
      walk(path, relDir ? `${relDir}/${name}` : name);
      continue;
    }
    if (name.startsWith(".")) continue;
    if (name.endsWith(".gz")) {
      rmSync(path, { force: true });
      removedGz += 1;
      continue;
    }
    // Root server manifests stay uncompressed and never carry a `.br` sidecar.
    if (relDir === "" && (ROOT_MANIFESTS.has(name) || (name.endsWith(".br") && ROOT_MANIFESTS.has(name.slice(0, -3))))) {
      if (name.endsWith(".br")) rmSync(path, { force: true });
      continue;
    }
    if (!TEXT.has(extname(name))) continue;
    if (fresh(`${path}.br`, stat.mtimeMs)) {
      kept += 1;
    } else {
      const bytes = readFileSync(path);
      writeFileSync(
        `${path}.br`,
        brotliCompressSync(bytes, {
          params: {
            [constants.BROTLI_PARAM_QUALITY]: constants.BROTLI_MAX_QUALITY,
            [constants.BROTLI_PARAM_MODE]: constants.BROTLI_MODE_TEXT,
          },
        }),
      );
      count += 1;
    }
    if (STRIP_RAW) {
      rmSync(path);
      stripped += 1;
    }
  }
}

walk(DIST, "");
const modeNote = STRIP_RAW ? `, ${stripped} raw copies stripped (.br-only)` : " (.br only, no .gz)";
const gzNote = removedGz > 0 ? `, ${removedGz} stale .gz removed` : "";
console.log(`compress-the-build: ${count} files compressed, ${kept} already fresh${modeNote}${gzNote}`);
