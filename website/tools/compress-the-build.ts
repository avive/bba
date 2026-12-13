// A `.br` (top quality) and a `.gz` (level 9) beside every text file in
// `dist/`, so bba-server can answer `Accept-Encoding` without compressing
// at request time (docs/website-spec.md §9). Dot-folders are skipped.

import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";

const DIST = fileURLToPath(new URL("../dist", import.meta.url));
const TEXT = new Set([".html", ".js", ".css", ".svg", ".json", ".xml", ".txt", ".md", ".webmanifest"]);

let count = 0;
function walk(dir: string): void {
  for (const name of readdirSync(dir)) {
    if (name.startsWith(".")) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      walk(path);
      continue;
    }
    if (!TEXT.has(extname(name))) continue;
    const bytes = readFileSync(path);
    writeFileSync(`${path}.br`, brotliCompressSync(bytes, {
      params: { [constants.BROTLI_PARAM_QUALITY]: constants.BROTLI_MAX_QUALITY },
    }));
    writeFileSync(`${path}.gz`, gzipSync(bytes, { level: 9 }));
    count += 1;
  }
}

walk(DIST);
console.log(`compress-the-build: ${count} files, each with .br and .gz`);
