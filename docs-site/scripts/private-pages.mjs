// Copies the private pages into dist/ after astro build and before agent-layer.mjs, so each one
// gets its CSP entry (spec §6.8). Local builds only: see privatePages() in site.config.mjs.
//
// The pages come from a manifest outside open/ and are written only into dist/, which git ignores.
// They never enter public/, nav.json, the twins, llms.txt, the sitemap or the docs MCP.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { PRIVATE_MANIFEST, PRIVATE_PAGES_ALLOWED, privatePages } from '../site.config.mjs';
import { DIST_DIR } from './lib.mjs';

if (!existsSync(DIST_DIR)) {
	console.error('private-pages.mjs: dist/ not found; run astro build first');
	process.exit(1);
}

const pages = privatePages();
for (const page of pages) {
	const out = join(DIST_DIR, page.path, 'index.html');
	mkdirSync(join(DIST_DIR, page.path), { recursive: true });
	writeFileSync(out, readFileSync(page.source));
}

if (pages.length) console.log(`private-pages.mjs: added ${pages.length} private page(s) from ${PRIVATE_MANIFEST} (local build only)`);
else if (!PRIVATE_PAGES_ALLOWED()) console.log('private-pages.mjs: none added (this build names a real origin, so it may be deployed)');
else console.log('private-pages.mjs: none added');
