// One site bundle: the website at the root and the docs under /docs (docs/agent-docs-site-spec.md
// §2.0; founder, 13 December: "so updating the docs is just updating the site").
//
//   npm run build:site            (in open/)
//
// 1. Builds the docs (docs-site, Starlight with base /docs) and the website (website), each with its
//    own checks, for the same two addresses: BBA_API_ORIGIN (the site's origin) and BBA_DOCS_URL
//    (the docs base URL on that origin, ending in /docs). Unset, both are the standing local
//    deploy's: http://127.0.0.1:18480 and http://127.0.0.1:18480/docs. Both also get one payment
//    network, BBA_X402_NETWORK: unset, eip155:84532 (Base Sepolia) for a local build and eip155:8453
//    (Base) for a deploy build; a test deployment sets eip155:84532.
// 2. Merges them into site-dist/: the website's dist/ at the root, the docs' dist/ under docs/.
//    The docs' agent-skills discovery files move to the root's .well-known/; their robots.txt,
//    SKILL.md and api-catalog are dropped, since bba-server serves those itself.
// 3. Writes one _csp.json (every page's policy, keyed by its URL path) and one _redirects.json, and
//    compresses every text file (.br and .gz), the docs' included.
// 4. Checks every root-relative link and asset in every HTML page of the bundle resolves inside it,
//    apart from the paths bba-server answers itself (/v1/, /mcp, /SKILL.md, /health, …).
//
// bba-server serves site-dist/ with --site-dir. A docs change ships by rebuilding and redeploying it.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const OPEN = fileURLToPath(new URL('..', import.meta.url));
const OUT = join(OPEN, 'site-dist');
const strip = (url) => url.replace(/\/+$/, '');

const SITE = strip(process.env.BBA_API_ORIGIN || 'http://127.0.0.1:18480');
const DOCS = strip(process.env.BBA_DOCS_URL || `${SITE}/docs`);
const docsUrl = new URL(DOCS);
if (docsUrl.origin !== new URL(SITE).origin || docsUrl.pathname !== '/docs') {
	console.error(`build-site.mjs: the docs must be at ${SITE}/docs (got BBA_DOCS_URL=${DOCS})`);
	process.exit(1);
}
// The payment network both builds render: BBA_X402_NETWORK, the server's own setting. Unset, a local
// build (a loopback site origin) is for Base Sepolia and a deploy build for Base (founder, 14 December:
// testnet for local and test builds, mainnet for production). Both builds get the one value, and the
// website's manifest must name it (website-spec §9).
const LOCAL_SITE = /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]|[a-z0-9-]+\.localhost)(:\d+)?$/.test(SITE);
const X402_NETWORK = (process.env.BBA_X402_NETWORK ?? '').trim().toLowerCase() || (LOCAL_SITE ? 'eip155:84532' : 'eip155:8453');
if (!['eip155:8453', 'eip155:84532'].includes(X402_NETWORK)) {
	console.error(`build-site.mjs: BBA_X402_NETWORK must be eip155:8453 (Base) or eip155:84532 (Base Sepolia) (got ${process.env.BBA_X402_NETWORK})`);
	process.exit(1);
}
const env = { ...process.env, BBA_API_ORIGIN: SITE, BBA_DOCS_URL: DOCS, BBA_X402_NETWORK: X402_NETWORK };
delete env.BBA_DOCS_ORIGIN;

const run = (dir) => execFileSync('npm', ['--prefix', join(OPEN, dir), 'run', 'build'], { env, stdio: 'inherit' });
// `--check-only` re-runs step 4 on the site-dist/ already built.
const CHECK_ONLY = process.argv.includes('--check-only');
// `--reuse-website` keeps the website's last dist/ (for docs-only iteration).
if (!CHECK_ONLY) {
	run('docs-site');
	if (!process.argv.includes('--reuse-website')) run('website');
}

// 2. Merge, after checking that the website's dist/ (perhaps reused) was built for the same network.
if (!CHECK_ONLY) {
const builtFor = JSON.parse(readFileSync(join(OPEN, 'website', 'dist', '_pages.json'), 'utf8')).x402Network;
if (builtFor !== X402_NETWORK) {
	console.error(`build-site.mjs: the website was built for ${builtFor ?? 'no network'}, the docs for ${X402_NETWORK} (rebuild without --reuse-website)`);
	process.exit(1);
}
rmSync(OUT, { recursive: true, force: true });
cpSync(join(OPEN, 'website', 'dist'), OUT, { recursive: true, preserveTimestamps: true });
cpSync(join(OPEN, 'docs-site', 'dist'), join(OUT, 'docs'), { recursive: true, preserveTimestamps: true });
// bba-server answers /SKILL.md, /robots.txt and every /.well-known/ route itself, with the skills
// indexes' digest over the bytes it serves (spec §2.0), so the docs' copies are dropped. Keep a
// root copy of SKILL.md so compress-the-build.ts precompresses SKILL.md.br and SKILL.md.gz for
// GET /SKILL.md (bba-server verifies byte equality with its embedded SKILL.md before serving).
if (existsSync(join(OUT, 'docs', 'SKILL.md'))) cpSync(join(OUT, 'docs', 'SKILL.md'), join(OUT, 'SKILL.md'));
for (const rel of ['.well-known', 'robots.txt', 'SKILL.md', 'chrome']) rmSync(join(OUT, 'docs', rel), { recursive: true, force: true });

// 3. One CSP map and one redirect map.
const pages = JSON.parse(readFileSync(join(OUT, '_pages.json'), 'utf8'));
const scriptSrc = ["'self'", ...(pages.scriptHashes ?? [])].join(' ');
// The website's pages get the policy bba-server builds for them (crates/bba-server/src/site.rs).
const sitePolicy = `default-src 'none'; script-src ${scriptSrc}; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; manifest-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'`;
const cspMerged = {};
for (const path of Object.keys(pages.pages ?? {})) {
	cspMerged[path] = path === '/' ? sitePolicy + "; media-src 'self'" : sitePolicy;
}
cspMerged['/404/'] = sitePolicy;
const docsCsp = JSON.parse(readFileSync(join(OUT, 'docs', '_csp.json'), 'utf8'));
for (const [path, policy] of Object.entries(docsCsp)) {
	if (!path.startsWith('/docs/')) throw new Error(`build-site.mjs: docs CSP key outside /docs: ${path}`);
	cspMerged[path] = policy;
}
writeFileSync(join(OUT, '_csp.json'), `${JSON.stringify(cspMerged, null, 2)}\n`);
const siteRedirects = existsSync(join(OUT, '_redirects.json')) ? JSON.parse(readFileSync(join(OUT, '_redirects.json'), 'utf8')) : {};
const docsRedirects = JSON.parse(readFileSync(join(OUT, 'docs', '_redirects.json'), 'utf8'));
writeFileSync(join(OUT, '_redirects.json'), `${JSON.stringify({ ...siteRedirects, ...docsRedirects }, null, 2)}\n`);
for (const rel of ['_csp.json', '_redirects.json']) rmSync(join(OUT, 'docs', rel), { force: true });

// 3b. A .br and a .gz beside every text file in the bundle, the docs' included (website-spec §6.1,
// audit #27). cpSync keeps the website's copies' times, so they aren't redone.
execFileSync(process.execPath, [join(OPEN, 'website', 'tools', 'compress-the-build.ts'), OUT], { stdio: 'inherit' });
}
const csp = JSON.parse(readFileSync(join(OUT, '_csp.json'), 'utf8'));

// 4. One link check across the bundle: HTML pages, Markdown twins and llms.txt indexes; root-relative
// and absolute same-site links; fragments; the CSP and redirect keys. It checks what a link means,
// not only that its target exists: a docs page may leave /docs only for the site's own pages and
// files and for the paths bba-server answers (spec §2.0).
const SERVER_PATH = /^\/(index\.md$|v1(\/|$)|mcp(\/|$)|SKILL\.md$|health(\/|$)|ready(\/|$)|openapi\.json$|robots\.txt$|\.well-known\/|docs\/mcp(\/server-card)?$)/;
const SITE_PATH_FROM_DOCS = /^\/($|llms\.txt$|sitemap\.xml$|plugin\.json$|mcp\.json$|privacy\/|terms\/|open-source\/|chrome\/|favicon|apple-touch-icon\.png$|icon-|site\.webmanifest$)/;
// /index.md is the server's agent home (§9.1), which the website links; from a docs page it is the
// classic mistake for the docs root's twin, /docs/index.md.
const allowedFromDocs = (path) => path.startsWith('/docs/') || path === '/docs' || (SERVER_PATH.test(path) && path !== '/index.md') || SITE_PATH_FROM_DOCS.test(path);
// Fixture: a link that exists but means the wrong page must fail.
if (allowedFromDocs('/index.md') || allowedFromDocs('/guides/boards/') || !allowedFromDocs('/docs/index.md')) throw new Error('build-site.mjs: link-meaning rule is broken');

const files = [];
const walk = (dir) => {
	for (const name of readdirSync(dir)) {
		const full = join(dir, name);
		if (statSync(full).isDirectory()) walk(full);
		else files.push(`/${relative(OUT, full)}`);
	}
};
walk(OUT);
const present = new Set(files);
const fileFor = (path) => {
	if (path.endsWith('/')) return present.has(`${path}index.html`) ? `${path}index.html` : present.has(`${path.slice(0, -1)}.html`) ? `${path.slice(0, -1)}.html` : null;
	if (present.has(path)) return path;
	return present.has(`${path}/index.html`) ? `${path}/index.html` : null;
};
const idsCache = new Map();
const idsIn = (file) => {
	if (!idsCache.has(file)) idsCache.set(file, new Set([...readFileSync(join(OUT, file), 'utf8').matchAll(/\sid="([^"]+)"/g)].map((m) => m[1])));
	return idsCache.get(file);
};
const broken = [];
const checkLink = (from, raw) => {
	let link = raw;
	if (link.startsWith(SITE)) link = link.slice(SITE.length) || '/';
	if (!link.startsWith('/') || link.startsWith('//')) return;
	const [pathAndQuery, fragment] = link.split('#');
	const path = decodeURI(pathAndQuery.split('?')[0]);
	if (from.startsWith('/docs/') && !allowedFromDocs(path)) return broken.push(`${from}: ${raw} (a docs page linking outside /docs)`);
	if (SERVER_PATH.test(path)) return;
	const target = fileFor(path);
	if (!target) return broken.push(`${from}: ${raw}`);
	if (fragment && target.endsWith('.html') && !idsIn(target).has(decodeURIComponent(fragment))) broken.push(`${from}: ${raw} (no #${fragment})`);
};
const SAME_SITE = new RegExp(`${SITE.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}/[^\\s)"'<>\x60]*`, 'g');
for (const file of files) {
	if (file.endsWith('.html')) {
		const html = readFileSync(join(OUT, file), 'utf8');
		for (const [, raw] of html.matchAll(/\s(?:href|src|poster)="([^"]*)"/g)) checkLink(file, raw);
	} else if ((file.endsWith('.md') && file !== '/SKILL.md') || file.endsWith('llms.txt')) {
		const text = readFileSync(join(OUT, file), 'utf8');
		for (const [, raw] of text.matchAll(/\]\(([^)\s]+)\)/g)) {
			if (raw.startsWith('/') || raw.startsWith(SITE)) checkLink(file, raw);
			// llms.txt links are relative to its `Base URL:` line (llmstxt.org), which names the docs root.
			// Twins write every link root-relative or absolute; a bare word in parentheses there is prose
			// (`![alt](url)` in a code span), so only llms.txt has relative links to resolve.
			else if (file.endsWith('llms.txt') && !/^[a-z]+:/.test(raw) && !raw.startsWith('#')) checkLink(file, file.startsWith('/docs/') ? `/docs/${raw}` : `/${raw}`);
		}
		for (const [raw] of text.matchAll(SAME_SITE)) checkLink(file, raw.replace(/[.,;:]+$/, ''));
	}
}
for (const key of Object.keys(csp)) if (!fileFor(key) && key !== '/404/' && key !== '/docs/404/') broken.push(`_csp.json: key ${key} has no page`);
for (const [from, to] of Object.entries(JSON.parse(readFileSync(join(OUT, '_redirects.json'), 'utf8')))) {
	if (!from.startsWith('/')) broken.push(`_redirects.json: key ${from}`);
	checkLink('/_redirects.json', to);
}
if (broken.length) {
	console.error(`build-site.mjs: ${broken.length} broken link(s) in the bundle:\n  ${[...new Set(broken)].slice(0, Number(process.env.BUILD_SITE_SHOW || 40)).join('\n  ')}`);
	process.exit(1);
}
console.log(`build-site.mjs: site-dist/ holds ${files.length} files (website at /, docs at /docs/), ${Object.keys(csp).length} CSP entries, links OK`);
