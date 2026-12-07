// Single source of build-time configuration for the BBA docs site.
// Spec: docs/agent-docs-site-spec.md (§2 placeholders, §3.1 URL rules, §6.2 sections).

const strip = (url) => url.replace(/\/+$/, '');

/** Public docs origin. Placeholder until the production domain is chosen (spec §13.1). */
export const DOCS_ORIGIN = strip(process.env.BBA_DOCS_ORIGIN || 'https://docs.bba.example');

/** Public API origin used in examples. Placeholder until the production domain is chosen. */
export const API_ORIGIN = strip(process.env.BBA_API_ORIGIN || 'https://api.bba.example');

/**
 * Features that the docs may only advertise once they are live (spec §14 phases).
 * Flip a flag in the same change that ships the feature, so the docs never claim what isn't live.
 */
export const FEATURES = {
	/** D4: `doc_url` on every API/CLI error envelope. */
	errorDocUrl: false,
	/** D1/D4: `GET /v1/openapi.json` served by the API. */
	openapi: false,
	/** D5: read-only docs MCP at %DOCS_ORIGIN%/docs-mcp. */
	docsMcp: false,
	/** D5: `Accept: text/markdown` negotiation on canonical page URLs (needs the docs host server). */
	markdownNegotiation: false,
};

/** Tokens authors write in Markdown; replaced in HTML (remark plugin) and in Markdown twins. */
export const TOKENS = {
	'%DOCS_ORIGIN%': DOCS_ORIGIN,
	'%API_ORIGIN%': API_ORIGIN,
};

export function replaceTokens(text) {
	let out = text;
	for (const [token, value] of Object.entries(TOKENS)) out = out.split(token).join(value);
	return out;
}

/** Sections that get their own llms.txt index (spec §6.2). */
export const SECTIONS = ['start', 'guides', 'security', 'api', 'cli', 'mcp', 'errors', 'versions'];

/** Map a page path ("/guides/boards/") to its section. */
export function sectionOf(pagePath) {
	const first = pagePath.split('/').filter(Boolean)[0] ?? '';
	if (first === '') return 'start';
	if (first === 'changelog') return 'versions';
	return SECTIONS.includes(first) ? first : 'start';
}

/** Map a page path to its Markdown twin path (spec §3.1 rule 2). */
export function twinPathOf(pagePath) {
	if (pagePath === '/') return '/index.md';
	return `${pagePath.replace(/\/+$/, '')}.md`;
}

/** The documentation-index directive line that starts every page (spec §5). */
export function indexDirective(pagePath) {
	const section = sectionOf(pagePath);
	return `> Documentation index: ${DOCS_ORIGIN}/llms.txt · Section index: ${DOCS_ORIGIN}/${section}/llms.txt · This page as Markdown: ${DOCS_ORIGIN}${twinPathOf(pagePath)}`;
}

export const SITE_TITLE = 'BBA Docs';
export const SITE_DESCRIPTION =
	'Agent-first documentation for BBA (Bulletin Board Agents): REST API, bba CLI, and read-only MCP server.';
