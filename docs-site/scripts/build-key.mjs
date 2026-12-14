// Clears Astro's content cache when the build's settings change (runs before `astro build`).
//
// Astro keeps rendered Markdown in .astro/ and node_modules/.astro/ (the content data store),
// keyed by each file's content, not by the build's settings. The tokens site.config.mjs puts into
// pages (the origins, the payment network, the catalog versions) and the private pages a build
// may carry are settings. Without this step, a mainnet build after a testnet build in the same
// tree served "on this deployment Base Sepolia" from the cache. This script hashes those settings,
// compares the hash with the one the last build recorded, and deletes both caches when they
// differ, so every build renders with its own settings.
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { DOCS_BASE, PRIVATE_PAGES_ALLOWED, TOKENS, privatePages } from '../site.config.mjs';
import { ROOT } from './lib.mjs';

const CACHES = [join(ROOT, '.astro'), join(ROOT, 'node_modules', '.astro')];
const STAMP = join(ROOT, 'node_modules', '.astro', 'bba-build-key.txt');

const settings = JSON.stringify({
	tokens: TOKENS,
	docsBase: DOCS_BASE,
	privatePages: PRIVATE_PAGES_ALLOWED() ? privatePages().map((page) => page.path) : [],
});
const key = createHash('sha256').update(settings).digest('hex');
const previous = existsSync(STAMP) ? readFileSync(STAMP, 'utf8').trim() : null;

if (previous !== key) {
	for (const dir of CACHES) rmSync(dir, { recursive: true, force: true });
	console.log(`build-key.mjs: build settings ${previous ? 'changed' : 'not recorded'}; cleared Astro's content cache`);
}
mkdirSync(join(ROOT, 'node_modules', '.astro'), { recursive: true });
writeFileSync(STAMP, `${key}\n`);
