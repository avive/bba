// Astro + Starlight configuration for the BBA agent docs site.
// Spec: docs/agent-docs-site-spec.md. The sidebar comes only from generated/nav.json (spec §3.2).
import { readFileSync } from 'node:fs';
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import remarkOrigins from './src/plugins/remark-origins.mjs';
import { DOCS_ORIGIN, SITE_DESCRIPTION, SITE_TITLE } from './site.config.mjs';

const nav = JSON.parse(readFileSync(new URL('./generated/nav.json', import.meta.url), 'utf8'));

// Top-level sections render expanded; nested reference groups render collapsed. Collapsed
// groups still emit every link into the static HTML (<details>), which the site check enforces.
const toSidebar = (items, depth) =>
	items.map((item) =>
		item.items
			? { label: item.label, collapsed: depth > 0, items: toSidebar(item.items, depth + 1) }
			: { label: item.label, link: item.path },
	);

export default defineConfig({
	site: DOCS_ORIGIN,
	trailingSlash: 'always',
	build: { format: 'directory', inlineStylesheets: 'never' },
	markdown: { remarkPlugins: [remarkOrigins] },
	integrations: [
		starlight({
			title: SITE_TITLE,
			description: SITE_DESCRIPTION,
			pagefind: false, // Search is deferred from the first release (spec §6.4).
			lastUpdated: false,
			sidebar: nav.map((section) => ({
				label: section.label,
				collapsed: false,
				items: toSidebar(section.items, 0),
			})),
			components: {
				Head: './src/components/Head.astro',
				PageTitle: './src/components/PageTitle.astro',
				SkipLink: './src/components/SkipLink.astro',
			},
			customCss: ['./src/styles/bba.css'],
		}),
	],
});
