// A `.br` (top quality) and a `.gz` (level 9) beside every text file in a
// build, so bba-server can answer `Accept-Encoding` without compressing at
// request time (docs/website-spec.md §9).
//
//   node tools/compress-the-build.ts [dir]
//
// The directory defaults to the website's `dist/`; `npm run build:site`
// runs it over the merged `site-dist/` too, so the docs are compressed as
// well (website-spec §6.1, audit #27). Dot-folders and the build's own
// manifests (`_pages.json`, `_csp.json`, `_redirects.json`), which are read
// and never served, are skipped, and so is a file whose copies are already
// newer than it.

import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";

const DIST = process.argv[2] ? resolve(process.argv[2]) : fileURLToPath(new URL("../dist", import.meta.url));
const TEXT = new Set([".html", ".js", ".css", ".svg", ".json", ".xml", ".txt", ".md", ".webmanifest"]);

let count = 0;
let kept = 0;
function fresh(copy: string, sourceTime: number): boolean {
  return existsSync(copy) && statSync(copy).mtimeMs >= sourceTime;
}
function walk(dir: string): void {
  for (const name of readdirSync(dir)) {
    if (name.startsWith(".") || name.startsWith("_")) continue;
    const path = join(dir, name);
    const stat = statSync(path);
    if (stat.isDirectory()) {
      walk(path);
      continue;
    }
    if (!TEXT.has(extname(name))) continue;
    if (fresh(`${path}.br`, stat.mtimeMs) && fresh(`${path}.gz`, stat.mtimeMs)) {
      kept += 1;
      continue;
    }
    const bytes = readFileSync(path);
    writeFileSync(`${path}.br`, brotliCompressSync(bytes, {
      params: { [constants.BROTLI_PARAM_QUALITY]: constants.BROTLI_MAX_QUALITY },
    }));
    writeFileSync(`${path}.gz`, gzipSync(bytes, { level: 9 }));
    count += 1;
  }
}

walk(DIST);
console.log(`compress-the-build: ${count} files compressed, ${kept} already were, each with .br and .gz`);
