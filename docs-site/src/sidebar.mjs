// Shared docs navigation tree and fingerprinted asset metadata (docs/agent-docs-site-spec.md §3.2).
// Pure module (no filesystem reads): callers pass `nav` (generated/nav.json), `explainers`
// (EXPLAINERS + local-only privatePages()), and `loaderSource` (src/sidebar-loader.js) so Astro's
// SSR bundle under `dist/.prerender/` never depends on relative filesystem paths.

import { createHash } from 'node:crypto';

/** Normalize a docs URL path so comparisons ignore missing trailing slashes. */
export function normalizeNavHref(href) {
	if (!href || href === '/') return '/';
	return href.endsWith('/') ? href : `${href}/`;
}

function mapSidebarItems(items, depth, base) {
	return items.map((item) =>
		item.items
			? {
					label: item.label,
					collapsed: depth > 0,
					items: mapSidebarItems(item.items, depth + 1, base),
				}
			: {
					label: item.label,
					href: `${base}${item.path}`,
				},
	);
}

/**
 * Build the complete sidebar tree in exact spec §3.2 order: every section from `generated/nav.json`,
 * with the standalone Explainers group spliced directly after "Start here" (index 0).
 * Top-level sections render expanded (`collapsed: false`); nested reference groups render collapsed
 * (`collapsed: true`), matching `astro.config.mjs`.
 */
export function buildFullSidebarTree(nav, explainers, base = '') {
	const explainerGroup = {
		label: 'Explainers',
		collapsed: false,
		items: explainers.map((page) => ({ label: page.label, href: `${base}${page.path}` })),
	};
	return nav
		.map((section) => ({
			label: section.label,
			collapsed: false,
			items: mapSidebarItems(section.items, 1, base),
		}))
		.flatMap((group, idx) => (idx === 0 ? [group, explainerGroup] : [group]));
}

/** First leaf `{ label, href }` in depth-first sidebar order inside a group's `items`. */
export function firstLeafOf(items) {
	for (const item of items) {
		if (item.items) {
			const nested = firstLeafOf(item.items);
			if (nested) return nested;
		} else if (item.href) {
			return item;
		}
	}
	return null;
}

/**
 * Find the path of ancestor groups and matching leaf for `targetHref` within `items`.
 * Returns `{ groups: Array<{ label: string }>, leaf: { label: string, href: string } }` or `null`.
 */
export function findCurrentTrail(items, targetHref) {
	const wanted = normalizeNavHref(targetHref);
	for (const item of items) {
		if (item.items) {
			const found = findCurrentTrail(item.items, wanted);
			if (found) {
				return { groups: [{ label: item.label }, ...found.groups], leaf: found.leaf };
			}
		} else if (item.href && normalizeNavHref(item.href) === wanted) {
			return { groups: [], leaf: item };
		}
	}
	return null;
}

/** Flatten all leaf `{ label, href }` entries in depth-first sidebar order. */
export function flattenSidebarTree(items, out = []) {
	for (const item of items) {
		if (item.items) flattenSidebarTree(item.items, out);
		else if (item.href) out.push(item);
	}
	return out;
}

/**
 * Compute deterministic content-hashed paths and JSON payload for the shared sidebar asset
 * (`_astro/sidebar.<hash>.json`) and its external loader script (`_astro/sidebar-loader.<hash>.js`).
 * Both live under `_astro/` so `bba-server` serves them `Cache-Control: public, max-age=31536000, immutable`.
 */
export function buildSidebarAsset({ nav, explainers, base = '', loaderSource }) {
	const tree = buildFullSidebarTree(nav, explainers, base);
	const treeJson = JSON.stringify(tree);
	const hash = createHash('sha256').update(treeJson, 'utf8').digest('hex').slice(0, 12);
	const payload = JSON.stringify({ hash, items: tree });
	const jsonFilename = `sidebar.${hash}.json`;
	const jsonRelPath = `_astro/${jsonFilename}`;
	const jsonUrl = `${base}/${jsonRelPath}`;

	const scriptHash = createHash('sha256').update(loaderSource, 'utf8').digest('hex').slice(0, 12);
	const scriptFilename = `sidebar-loader.${scriptHash}.js`;
	const scriptRelPath = `_astro/${scriptFilename}`;
	const scriptUrl = `${base}/${scriptRelPath}`;

	return {
		tree,
		hash,
		payload,
		jsonFilename,
		jsonRelPath,
		jsonUrl,
		scriptHash,
		scriptFilename,
		scriptRelPath,
		scriptUrl,
	};
}

/** Deterministic unique HTML id generator for section headings on `/docs/all/`. */
export function createHeadingSlugger() {
	const counts = new Map();
	return (label) => {
		const base =
			String(label)
				.toLowerCase()
				.replace(/[^a-z0-9]+/g, '-')
				.replace(/^-+|-+$/g, '') || 'section';
		const seen = counts.get(base) ?? 0;
		counts.set(base, seen + 1);
		return seen === 0 ? base : `${base}-${seen + 1}`;
	};
}
