// Builds generated/nav.json: the single navigation tree behind the sidebar, every llms.txt,
// sitemap.xml and the docs MCP list_docs tool (spec §3.2).
//
// Inputs:
//   nav/manual.json               hand-written sections and their order
//   generated/reference-nav.json  reference items emitted by bba-docgen (optional until D1/D2b land)
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { GENERATED_DIR, NAV_FILE, ROOT, sourceFileOf, flattenNav } from './lib.mjs';

const manual = JSON.parse(readFileSync(join(ROOT, 'nav', 'manual.json'), 'utf8'));
const referencePath = join(GENERATED_DIR, 'reference-nav.json');
const reference = existsSync(referencePath) ? JSON.parse(readFileSync(referencePath, 'utf8')) : {};

const nav = manual.sections.map((section) => {
	const generated = section.generated ? (reference[section.generated] ?? []) : [];
	return { label: section.label, section: section.section, items: [...section.items, ...generated] };
});

const problems = [];
const seen = new Set();
for (const page of flattenNav(nav)) {
	if (!/^\/([a-z0-9-]+\/)*$/.test(page.path)) problems.push(`invalid page path (lowercase kebab with trailing slash): ${page.path}`);
	if (seen.has(page.path)) problems.push(`duplicate nav path: ${page.path}`);
	seen.add(page.path);
	if (!sourceFileOf(page.path)) problems.push(`nav entry has no source file: ${page.path}`);
}

// Local authoring only: BBA_NAV_ALLOW_MISSING=1 drops nav entries whose page is not written yet.
// CI and release builds never set it, so a missing page always fails the build there.
if (process.env.BBA_NAV_ALLOW_MISSING === '1') {
	const missing = problems.filter((p) => p.startsWith('nav entry has no source file'));
	for (const p of missing) console.warn(`nav.mjs: skipping (BBA_NAV_ALLOW_MISSING): ${p}`);
	const prune = (items) =>
		items
			.map((item) => (item.items ? { ...item, items: prune(item.items) } : item))
			.filter((item) => (item.items ? item.items.length > 0 : sourceFileOf(item.path)));
	for (const section of nav) section.items = prune(section.items);
	problems.splice(0, problems.length, ...problems.filter((p) => !p.startsWith('nav entry has no source file')));
}
if (problems.length) {
	console.error(`nav.mjs: ${problems.length} problem(s):\n  ${problems.join('\n  ')}`);
	process.exit(1);
}

const finalNav = nav.filter((section) => section.items.length > 0);
mkdirSync(GENERATED_DIR, { recursive: true });
writeFileSync(NAV_FILE, `${JSON.stringify(finalNav, null, '\t')}\n`);
console.log(`nav.mjs: wrote ${flattenNav(finalNav).length} pages to generated/nav.json`);
