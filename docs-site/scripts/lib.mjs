// Shared helpers for the docs-site build scripts (nav, agent layer, checks).
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parse as parseYaml } from 'yaml';

export const ROOT = fileURLToPath(new URL('..', import.meta.url));
export const CONTENT_DIR = join(ROOT, 'src', 'content', 'docs');
export const GENERATED_DIR = join(ROOT, 'generated');
export const DIST_DIR = join(ROOT, 'dist');
export const NAV_FILE = join(GENERATED_DIR, 'nav.json');

/** Resolve a page path ("/guides/boards/") to its Markdown source file, or null. */
export function sourceFileOf(pagePath) {
	const rel = pagePath.replace(/^\/+|\/+$/g, '');
	const candidates = rel === '' ? ['index.md'] : [`${rel}.md`, `${rel}/index.md`];
	for (const candidate of candidates) {
		const full = join(CONTENT_DIR, candidate);
		if (existsSync(full)) return full;
	}
	return null;
}

/** Split a Markdown file into { frontmatterText, data, body }. */
export function splitFrontmatter(text) {
	const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(text);
	if (!match) return { frontmatterText: '', data: {}, body: text };
	return {
		frontmatterText: match[1],
		data: parseYaml(match[1]) ?? {},
		body: text.slice(match[0].length),
	};
}

/** Flatten the nav tree into ordered page entries: { label, path, section, groupPath }. */
export function flattenNav(nav) {
	const pages = [];
	const walk = (items, section, groupPath) => {
		for (const item of items) {
			if (item.items) walk(item.items, section, [...groupPath, item.label]);
			else pages.push({ label: item.label, path: item.path, section, groupPath });
		}
	};
	for (const sec of nav) walk(sec.items, sec.section, [sec.label]);
	return pages;
}

export function loadNav() {
	return JSON.parse(readFileSync(NAV_FILE, 'utf8'));
}

/** Recursively list files under a directory (relative POSIX paths). */
export function listFiles(dir) {
	const out = [];
	const walk = (d) => {
		for (const name of readdirSync(d)) {
			const full = join(d, name);
			if (statSync(full).isDirectory()) walk(full);
			else out.push(relative(dir, full).split(sep).join('/'));
		}
	};
	if (existsSync(dir)) walk(dir);
	return out;
}
