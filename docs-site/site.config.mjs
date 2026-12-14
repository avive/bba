// Single source of build-time configuration for the hg docs site.
// Spec: docs/agent-docs-site-spec.md (§2 placeholders, §3.1 URL rules, §6.2 sections).

import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const strip = (url) => url.replace(/\/+$/, '');

/**
 * The docs base URL a build gets when no docs setting is given: the standing local deploy's, so a
 * local build links only local addresses (founder, 13 December: "local should be local").
 */
export const PLACEHOLDER_DOCS_ORIGIN = 'http://127.0.0.1:18480/docs';

/**
 * The docs base URL (spec §2.0): the site origin plus `/docs` since the docs moved under the apex
 * (founder, 13 December). BBA_DOCS_URL sets it. BBA_DOCS_ORIGIN, the older origin-only setting, is
 * still read when BBA_DOCS_URL is absent, so a deploy that sets only it keeps building at `/`.
 * The name DOCS_ORIGIN is kept for this value throughout the build.
 */
const DOCS_ENV = (process.env.BBA_DOCS_URL || process.env.BBA_DOCS_ORIGIN || '').trim();
export const DOCS_ORIGIN = strip(DOCS_ENV || PLACEHOLDER_DOCS_ORIGIN);

/** The path the docs are served under: `/docs`, or `` for a build at an origin's root. */
export const DOCS_BASE = strip(new URL(DOCS_ORIGIN).pathname);

/** A docs page path (`/guides/boards/`) as a URL path under the base (`/docs/guides/boards/`). */
export const withBase = (path) => `${DOCS_BASE}${path}`;

/** True for a build with no docs setting at all, which is never deployed (private pages need it). */
export const IS_LOCAL_BUILD = !DOCS_ENV;

/**
 * Standalone explainer pages for people, served as they are from public/ (spec §6.8). Each keeps
 * its own design and has no Markdown twin, so they stay out of nav.json, llms.txt and the docs MCP;
 * the sidebar links them in their own group.
 */
export const EXPLAINERS = [
	{ label: 'What hg is, in plain language', path: '/explainer/' },
	{ label: "Atoshi's Treasure: the launch game", path: '/game/' },
];

/** Every private page is served under this path, and only from a local build. */
export const PRIVATE_PREFIX = '/private/';

/**
 * The manifest of private pages kept outside open/. By default it is docs-private.json in the
 * private repo that holds open/ as a submodule; BBA_DOCS_PRIVATE_MANIFEST names another file.
 */
export const PRIVATE_MANIFEST =
	process.env.BBA_DOCS_PRIVATE_MANIFEST || fileURLToPath(new URL('../../docs-private.json', import.meta.url));

/**
 * The private pages this build adds (spec §6.8): `{ label, path, source }` with an absolute source.
 * Empty unless the build is local, the manifest exists, and BBA_DOCS_PRIVATE is not "0".
 * Throws on a malformed manifest so a typo can't publish a page at an unexpected path.
 */
export function privatePages() {
	if (!PRIVATE_PAGES_ALLOWED() || process.env.BBA_DOCS_PRIVATE === '0' || !existsSync(PRIVATE_MANIFEST)) return [];
	const manifest = JSON.parse(readFileSync(PRIVATE_MANIFEST, 'utf8'));
	const baseDir = dirname(PRIVATE_MANIFEST);
	return (manifest.pages ?? []).map((page) => {
		const pathOk = /^\/private\/([a-z0-9-]+\/)+$/.test(page.path ?? '');
		if (!pathOk || !page.label || !page.source) {
			throw new Error(`${PRIVATE_MANIFEST}: each page needs a label, a source and a path under ${PRIVATE_PREFIX} (got ${JSON.stringify(page)})`);
		}
		const source = resolve(baseDir, page.source);
		if (!existsSync(source)) throw new Error(`${PRIVATE_MANIFEST}: missing source ${source}`);
		return { label: page.label, path: page.path, source };
	});
}

/** Public API origin used in examples. Placeholder until the production domain is chosen. */
export const API_ORIGIN = strip(process.env.BBA_API_ORIGIN || 'http://127.0.0.1:18480');

/**
 * A build whose two origins are plain-http loopback hosts: the standing local deploy (`bba-eval
 * local-deploy`, http://127.0.0.1:18480 and http://docs.localhost:18480), which a local build with
 * no env vars also defaults to, so every link resolves on the founder's machine ("local should be
 * local"). Such a build is never deployed, so check.mjs doesn't ask it for real https origins.
 */
const LOOPBACK_ORIGIN = /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]|[a-z0-9-]+\.localhost)(:\d+)?(\/[a-z0-9-]+)*$/;
export const IS_LOOPBACK_BUILD = LOOPBACK_ORIGIN.test(DOCS_ORIGIN) && LOOPBACK_ORIGIN.test(API_ORIGIN);

/**
 * The payment network the deployment settles on: `BBA_X402_NETWORK`, the server's own setting, so
 * one deployment environment gives the server and its pages the same network: Base (`eip155:8453`)
 * or Base Sepolia (`eip155:84532`). Any other value fails the build, so no page guesses whether the
 * money is real. Unset, the default follows the build (founder, 14 December: testnet for local and
 * test builds, mainnet for production): a build whose API origin is loopback is for Base Sepolia, and
 * a deploy build is for Base. A test deployment sets eip155:84532. The website reads it the same
 * way (src/network.ts).
 */
// Each network's name and the server's defaults for it: the USDC contract and its EIP-712 name
// (crates/bba-server/src/payments/types.rs), so a docs example never pairs one network with
// another's token, which the server refuses.
const X402_NETWORKS = {
	'eip155:8453': { name: 'Base', usdc: '0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913', tokenName: 'USD Coin' },
	'eip155:84532': { name: 'Base Sepolia', usdc: '0x036CbD53842c5426634e7929541eC2318f3dCF7e', tokenName: 'USDC' },
};
const DEFAULT_X402_NETWORK = LOOPBACK_ORIGIN.test(API_ORIGIN) ? 'eip155:84532' : 'eip155:8453';
export const X402_NETWORK = (process.env.BBA_X402_NETWORK ?? '').trim().toLowerCase() || DEFAULT_X402_NETWORK;
if (!Object.hasOwn(X402_NETWORKS, X402_NETWORK)) {
	throw new Error(`BBA_X402_NETWORK=${process.env.BBA_X402_NETWORK}: the docs know only eip155:8453 (Base) and eip155:84532 (Base Sepolia)`);
}
export const X402_NETWORK_NAME = X402_NETWORKS[X402_NETWORK].name;

/**
 * Facts the generated catalogs hold (bba-docgen: generated/versions.json and openapi.json), so prose
 * never hardcodes a version or a count that drifts: the CLI and MCP server versions, and how many
 * signed operations accept envelope protocol 1, 2 or both (`x-bba-envelope-protocol-versions`).
 */
// Astro bundles this file into dist/ chunks, where import.meta.url no longer points here; the build
// runs in docs-site/, so the working directory is the fallback.
const GENERATED_DIR = [fileURLToPath(new URL('./generated/', import.meta.url)), resolve(process.cwd(), 'generated')].find((dir) =>
	existsSync(resolve(dir, 'versions.json')),
);
if (!GENERATED_DIR) throw new Error('site.config.mjs: generated/versions.json not found (run from open/docs-site)');
const GENERATED_JSON = (name) => JSON.parse(readFileSync(resolve(GENERATED_DIR, name), 'utf8'));
const VERSIONS_JSON = GENERATED_JSON('versions.json');
const ENVELOPE_COUNTS = { v1: 0, v2: 0, both: 0 };
for (const item of Object.values(GENERATED_JSON('openapi.json').paths)) {
	for (const op of Object.values(item)) {
		const versions = (op && op['x-bba-envelope-protocol-versions']) || [];
		if (versions.length === 0) continue;
		const key = versions.includes(1) && versions.includes(2) ? 'both' : versions.includes(2) ? 'v2' : 'v1';
		ENVELOPE_COUNTS[key] += 1;
	}
}
if (ENVELOPE_COUNTS.v2 + ENVELOPE_COUNTS.both !== VERSIONS_JSON.api.envelope_protocol_versions.v2_accepted_on.length) {
	throw new Error('site.config.mjs: openapi.json and versions.json disagree on the operations that accept protocol 2');
}

/**
 * Private pages (founder documents) go only into builds that can't be deployed: one with no docs
 * setting, or one whose origins are both loopback (the standing local deploy). A build for a real
 * origin never carries them, and check.mjs fails one that does. BBA_DOCS_PRIVATE=0 leaves them out
 * of any build (the eval's).
 */
export function PRIVATE_PAGES_ALLOWED() {
	return IS_LOCAL_BUILD || IS_LOOPBACK_BUILD;
}

/**
 * Features that the docs may only advertise once they are live (spec §14 phases).
 * Flip a flag in the same change that ships the feature, so the docs never claim what isn't live.
 */
export const FEATURES = {
	/** D4: `doc_url` on every API/CLI error envelope. */
	errorDocUrl: true,
	/** D1/D4: `GET /v1/openapi.json` served by the API. */
	openapi: true,
	/** D5: read-only docs MCP at %DOCS_ORIGIN%/docs-mcp. */
	docsMcp: true,
	/** D5: `Accept: text/markdown` negotiation on canonical page URLs (needs the docs host server). */
	markdownNegotiation: true,
};

/** Tokens authors write in Markdown; replaced in HTML (remark plugin) and in Markdown twins. */
export const TOKENS = {
	// The docs MCP endpoint: /docs/mcp under the docs base (spec §2.0), /docs-mcp on a docs host.
	'%DOCS_MCP%': DOCS_BASE ? `${DOCS_ORIGIN}/mcp` : `${DOCS_ORIGIN}/docs-mcp`,
	'%DOCS_ORIGIN%': DOCS_ORIGIN,
	'%API_ORIGIN%': API_ORIGIN,
	// The payment network (above): its CAIP-2 ID, its name in prose, and the server's default USDC
	// contract and EIP-712 token name on it.
	'%X402_NETWORK%': X402_NETWORK,
	'%X402_NETWORK_NAME%': X402_NETWORK_NAME,
	'%X402_USDC_CONTRACT%': X402_NETWORKS[X402_NETWORK].usdc,
	'%X402_TOKEN_NAME%': X402_NETWORKS[X402_NETWORK].tokenName,
	// From the generated catalogs (above).
	'%CLI_VERSION%': VERSIONS_JSON.cli.latest,
	'%MCP_SERVER_VERSION%': VERSIONS_JSON.mcp.server_version,
	'%V2_ONLY_OPERATIONS%': String(ENVELOPE_COUNTS.v2),
	'%V2_DUAL_OPERATIONS%': String(ENVELOPE_COUNTS.both),
	'%V1_ONLY_OPERATIONS%': String(ENVELOPE_COUNTS.v1),
};

/**
 * The production origins built into `hgy` and `bba-server`. Generated text (the CLI's help, SKILL.md)
 * carries them literally; a build for other origins (a local one) rewrites them, so every link on a
 * local site stays local. The docs origin is replaced first because it contains the API origin's host.
 */
export const PRODUCTION_DOCS_ORIGIN = 'https://hyperground.net/docs';
export const PRODUCTION_API_ORIGIN = 'https://hyperground.net';
/** The docs' address before they moved under /docs; generated text may still carry it. */
export const LEGACY_DOCS_ORIGIN = 'https://docs.hyperground.net';

export function replaceTokens(text) {
	let out = text;
	for (const [token, value] of Object.entries(TOKENS)) out = out.split(token).join(value);
	if (DOCS_ORIGIN !== LEGACY_DOCS_ORIGIN) out = out.split(LEGACY_DOCS_ORIGIN).join(DOCS_ORIGIN);
	if (DOCS_ORIGIN !== PRODUCTION_DOCS_ORIGIN) out = out.split(PRODUCTION_DOCS_ORIGIN).join(DOCS_ORIGIN);
	// The API origin is a prefix of the docs URL: replace it only where it isn't already part of one.
	if (API_ORIGIN !== PRODUCTION_API_ORIGIN) out = out.replace(/https:\/\/hyperground\.net(?!\/docs\b)/g, (m, offset) => (out.startsWith(DOCS_ORIGIN, offset) ? m : API_ORIGIN));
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

// Short, so `<title>Page | hg Docs</title>` fits the 60-character budget (website-spec §6.1).
export const SITE_TITLE = 'hg Docs';
export const SITE_DESCRIPTION =
	'Agent-first documentation for Hyperground (hg): the REST API, the hgy CLI, and the read-only MCP server.';
