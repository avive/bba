// Astro + Starlight configuration for the Hyperground agent docs site.
// Spec: docs/agent-docs-site-spec.md. The sidebar comes only from generated/nav.json (spec §3.2).
import { readFileSync } from 'node:fs';
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import remarkOrigins from './src/plugins/remark-origins.mjs';
import { DOCS_BASE, DOCS_ORIGIN, EXPLAINERS, SITE_DESCRIPTION, SITE_TITLE, privatePages } from './site.config.mjs';

const nav = JSON.parse(readFileSync(new URL('./generated/nav.json', import.meta.url), 'utf8'));

// The explainers are standalone pages, not nav pages (spec §6.8): they get a sidebar group of their
// own, after "Start here", and never enter nav.json. Private pages join it in local builds only.
const explainerGroup = {
	label: 'Explainers',
	collapsed: false,
	items: [...EXPLAINERS, ...privatePages()].map((page) => ({ label: page.label, link: page.path })),
};

// Top-level sections render expanded; nested reference groups render collapsed. Starlight uses this
// tree for previous/next pagination on every page, while `src/components/Sidebar.astro` replaces
// the repeated per-page sidebar HTML with a minimal no-JS section nav plus one shared,
// immutable-cached `_astro/sidebar.<hash>.json` asset loaded once in browsers (spec §3.2).
const toSidebar = (items, depth) =>
	items.map((item) =>
		item.items
			? { label: item.label, collapsed: depth > 0, items: toSidebar(item.items, depth + 1) }
			: { label: item.label, link: item.path }, // Starlight adds `base` itself
	);

export default defineConfig({
	// The docs live under the site origin's /docs (spec §2.0): `base` prefixes every page and asset.
	site: new URL(DOCS_ORIGIN).origin,
	base: DOCS_BASE || '/',
	trailingSlash: 'always',
	build: { format: 'directory', inlineStylesheets: 'never' },
	markdown: { remarkPlugins: [remarkOrigins] },
	integrations: [
		starlight({
			title: SITE_TITLE,
			description: SITE_DESCRIPTION,
			pagefind: false, // Search is deferred from the first release (spec §6.4).
			lastUpdated: false,
			// A page's sections are listed on the left, nested under it in the sidebar, as on every other
			// long page (scripts/chrome.mjs, docs/website-spec.md §5.2), not in a right-hand column.
			tableOfContents: false,
			sidebar: nav
				.map((section) => ({
					label: section.label,
					collapsed: false,
					items: toSidebar(section.items, 0),
				}))
				.flatMap((group, i) => (i === 0 ? [group, explainerGroup] : [group])),
			components: {
				Head: './src/components/Head.astro',
				ThemeProvider: './src/components/ThemeProvider.astro',
				Header: './src/components/Header.astro',
				Footer: './src/components/Footer.astro',
				PageFrame: './src/components/PageFrame.astro',
				Sidebar: './src/components/Sidebar.astro',
				ThemeSelect: './src/components/ThemeSelect.astro',
				PageTitle: './src/components/PageTitle.astro',
				SkipLink: './src/components/SkipLink.astro',
			},
			customCss: ['./src/styles/bba.css'],
		}),
	],
});
