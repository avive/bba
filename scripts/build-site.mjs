// One site bundle: the website at the root and the docs under /docs (docs/agent-docs-site-spec.md
// §2.0; founder, 13 December: "so updating the docs is just updating the site").
//
//   npm run build:site            (in open/)
//
// 1. Builds the docs (docs-site, Starlight with base /docs) and the website (website), each with its
//    own checks, for the same two addresses: BBA_API_ORIGIN (the site's origin) and BBA_DOCS_URL
//    (the docs base URL on that origin, ending in /docs). Unset, both are the standing local
//    deploy's: http://127.0.0.1:18480 and http://127.0.0.1:18480/docs.
// 2. Merges them into site-dist/: the website's dist/ at the root, the docs' dist/ under docs/.
//    The docs' agent-skills discovery files move to the root's .well-known/; their robots.txt,
//    SKILL.md and api-catalog are dropped, since bba-server serves those itself.
// 3. Writes one _csp.json (every page's policy, keyed by its URL path) and one _redirects.json.
// 4. Checks every root-relative link and asset in every HTML page of the bundle resolves inside it,
//    apart from the paths bba-server answers itself (/v1/, /mcp, /SKILL.md, /health, …).
//
// bba-server serves site-dist/ with --site-dir. A docs change ships by rebuilding and redeploying it.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, readFileSync, readdirSync, renameSync, rmSync, statSync, writeFileSync, mkdirSync } from 'node:fs';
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
const env = { ...process.env, BBA_API_ORIGIN: SITE, BBA_DOCS_URL: DOCS };
delete env.BBA_DOCS_ORIGIN;

const run = (dir) => execFileSync('npm', ['--prefix', join(OPEN, dir), 'run', 'build'], { env, stdio: 'inherit' });
run('docs-site');
run('website');

// 2. Merge.
rmSync(OUT, { recursive: true, force: true });
cpSync(join(OPEN, 'website', 'dist'), OUT, { recursive: true });
cpSync(join(OPEN, 'docs-site', 'dist'), join(OUT, 'docs'), { recursive: true });
mkdirSync(join(OUT, '.well-known'), { recursive: true });
for (const rel of ['agent-skills/index.json', 'skills/index.json']) {
	const from = join(OUT, 'docs', '.well-known', rel);
	if (!existsSync(from)) throw new Error(`build-site.mjs: docs build has no .well-known/${rel}`);
	mkdirSync(join(OUT, '.well-known', rel, '..'), { recursive: true });
	renameSync(from, join(OUT, '.well-known', rel));
}
for (const rel of ['.well-known', 'robots.txt', 'SKILL.md', 'chrome']) rmSync(join(OUT, 'docs', rel), { recursive: true, force: true });

// 3. One CSP map and one redirect map.
const pages = JSON.parse(readFileSync(join(OUT, '_pages.json'), 'utf8'));
const scriptSrc = ["'self'", ...(pages.scriptHashes ?? [])].join(' ');
// The website's pages get the policy bba-server builds for them (crates/bba-server/src/site.rs).
const sitePolicy = `default-src 'none'; script-src ${scriptSrc}; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; manifest-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'`;
const csp = {};
for (const path of Object.keys(pages.pages ?? {})) csp[path] = sitePolicy;
csp['/404/'] = sitePolicy;
const docsCsp = JSON.parse(readFileSync(join(OUT, 'docs', '_csp.json'), 'utf8'));
for (const [path, policy] of Object.entries(docsCsp)) {
	if (!path.startsWith('/docs/')) throw new Error(`build-site.mjs: docs CSP key outside /docs: ${path}`);
	csp[path] = policy;
}
writeFileSync(join(OUT, '_csp.json'), `${JSON.stringify(csp, null, 2)}\n`);
const siteRedirects = existsSync(join(OUT, '_redirects.json')) ? JSON.parse(readFileSync(join(OUT, '_redirects.json'), 'utf8')) : {};
const docsRedirects = JSON.parse(readFileSync(join(OUT, 'docs', '_redirects.json'), 'utf8'));
writeFileSync(join(OUT, '_redirects.json'), `${JSON.stringify({ ...siteRedirects, ...docsRedirects }, null, 2)}\n`);
for (const rel of ['_csp.json', '_redirects.json']) rmSync(join(OUT, 'docs', rel), { force: true });

// 4. One link check across the bundle.
const SERVER_PATHS = /^\/(v1(\/|$)|mcp(\/|$)|SKILL\.md$|health(\/|$)|ready(\/|$)|openapi\.json$|robots\.txt$|\.well-known\/api-catalog$|docs\/mcp(\/|$))/;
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
const resolves = (path) => {
	if (SERVER_PATHS.test(path)) return true;
	if (path.endsWith('/')) return present.has(`${path}index.html`);
	return present.has(path) || present.has(`${path}/index.html`);
};
const broken = [];
for (const file of files.filter((f) => f.endsWith('.html'))) {
	const html = readFileSync(join(OUT, file), 'utf8');
	for (const [, raw] of html.matchAll(/\s(?:href|src)="(\/(?!\/)[^"#?]*)[^"]*"/g)) {
		if (!resolves(decodeURI(raw))) broken.push(`${file}: ${raw}`);
	}
}
if (broken.length) {
	console.error(`build-site.mjs: ${broken.length} broken link(s) in the bundle:\n  ${[...new Set(broken)].slice(0, 40).join('\n  ')}`);
	process.exit(1);
}
console.log(`build-site.mjs: site-dist/ holds ${files.length} files (website at /, docs at /docs/), ${Object.keys(csp).length} CSP entries, links OK`);
