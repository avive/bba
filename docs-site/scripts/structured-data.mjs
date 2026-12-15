// Schema.org JSON-LD `@graph` builder for every public docs page and standalone explainer.
// Unified `@id` anchors (`#organization`, `#website`) match `open/website/src/structured-data.ts`
// so crawlers and AI engines merge website and docs pages into one entity graph.
// Never emitted on 404 or `/private/` pages.
// Pure module (no filesystem reads): callers pass `existingPaths` collected from `generated/nav.json`
// so Astro's SSR bundle under `dist/.prerender/` never depends on relative filesystem paths.

import { sectionOf } from '../site.config.mjs';

const SECTION_LABELS = {
	start: 'Start here',
	guides: 'Guides',
	security: 'Security and privacy',
	api: 'API reference',
	cli: 'CLI reference',
	mcp: 'MCP reference',
	errors: 'Errors',
	versions: 'Versions and changelog',
};

/** Collect real page paths present in `generated/nav.json` (guaranteed 200 OK). */
export function collectNavPaths(items, out = new Set()) {
	for (const item of items) {
		if (item.items) collectNavPaths(item.items, out);
		else if (item.path) out.add(item.path);
	}
	return out;
}

/**
 * Build the JSON-LD `@graph` object for a public docs page (`kind !== 'explainer'`) or standalone
 * public explainer (`kind === 'explainer'`). Every URL uses `apiOrigin` or `docsOrigin` so local
 * builds never leak production URLs and every breadcrumb `item` resolves to a real 200 page.
 */
export function docsStructuredData({
	apiOrigin,
	docsOrigin,
	pagePath,
	title,
	description,
	kind,
	existingPaths = new Set(),
}) {
	const organizationId = `${apiOrigin}/#organization`;
	const websiteId = `${apiOrigin}/#website`;
	const shareImageUrl = `${apiOrigin}/share.png`;
	const pageUrl = `${docsOrigin}${pagePath}`;

	const organization = {
		'@type': 'Organization',
		'@id': organizationId,
		name: 'Hyperground',
		alternateName: 'Hyperground (hg)',
		url: `${apiOrigin}/`,
		logo: {
			'@type': 'ImageObject',
			url: `${apiOrigin}/icon-512.png`,
			width: 512,
			height: 512,
		},
		image: shareImageUrl,
		email: 'hello@hyperground.net',
		contactPoint: [
			{ '@type': 'ContactPoint', contactType: 'general', email: 'hello@hyperground.net' },
			{ '@type': 'ContactPoint', contactType: 'privacy', email: 'privacy@hyperground.net' },
		],
	};

	const website = {
		'@type': 'WebSite',
		'@id': websiteId,
		name: 'Hyperground',
		url: `${apiOrigin}/`,
		publisher: { '@id': organizationId },
		inLanguage: 'en',
	};

	const pageNode =
		pagePath === '/' || pagePath === '/all/'
			? {
					'@type': 'CollectionPage',
					'@id': `${pageUrl}#webpage`,
					url: pageUrl,
					name: title,
					description,
					isPartOf: { '@id': websiteId },
					publisher: { '@id': organizationId },
					primaryImageOfPage: shareImageUrl,
					inLanguage: 'en',
				}
			: {
					'@type': kind === 'explainer' ? 'Article' : 'TechArticle',
					'@id': `${pageUrl}#article`,
					url: pageUrl,
					headline: title,
					name: title,
					description,
					isPartOf: { '@id': websiteId },
					publisher: { '@id': organizationId },
					author: { '@id': organizationId },
					image: shareImageUrl,
					mainEntityOfPage: { '@type': 'WebPage', '@id': `${pageUrl}#webpage` },
					inLanguage: 'en',
				};

	const crumbs = [
		{ name: 'Home', item: `${apiOrigin}/` },
		{ name: 'Docs', item: `${docsOrigin}/` },
	];
	if (pagePath !== '/') {
		if (kind !== 'explainer') {
			const section = sectionOf(pagePath);
			const sectionPath = `/${section}/`;
			if (existingPaths.has(sectionPath) && pagePath !== sectionPath) {
				crumbs.push({ name: SECTION_LABELS[section] ?? section, item: `${docsOrigin}${sectionPath}` });
			}
			if (pagePath.startsWith('/api/schemas/') && pagePath !== '/api/schemas/' && existingPaths.has('/api/schemas/')) {
				crumbs.push({ name: 'Schemas', item: `${docsOrigin}/api/schemas/` });
			}
		}
		crumbs.push({ name: title, item: pageUrl });
	}

	const breadcrumb = {
		'@type': 'BreadcrumbList',
		itemListElement: crumbs.map((entry, idx) => ({
			'@type': 'ListItem',
			position: idx + 1,
			name: entry.name,
			item: entry.item,
		})),
	};

	return {
		'@context': 'https://schema.org',
		'@graph': [organization, website, pageNode, breadcrumb],
	};
}

/** Serialize JSON for safe embedding inside `<script type="application/ld+json">`. */
export function jsonInHtml(value) {
	return JSON.stringify(value).replaceAll('<', '\\u003c');
}
