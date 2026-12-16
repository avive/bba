// The frozen docs of each kept release (docs/agent-docs-site-spec.md §10.6), built into the site
// bundle under docs/releases/<release>/ by build-site.mjs, after the current docs.
//
// A frozen page can't know a newer release exists, so every release build regenerates each kept
// archive. It takes the tree of that release: the open/ commit that the root repository's tag
// (`server-v<x>`, releases.json `tag`) pins, read with `git archive` (no worktree). The current
// release, if it is one, is taken from this checkout. It builds that tree with the docs base
// /docs/releases/<x> and tells it the current release, the current docs' page list and the
// release history, which drive the older-release banner, the canonical links and the picker. The
// content is that release's, byte for byte, apart from those three.
//
// Each archive is cached under ~/.cache/hg-docs-archive/ by everything its output depends on,
// so a rebuild of the same release reuses it.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';

/** Files the bundle takes from bba-server or the website, dropped from each archive (as from the current docs). */
const SERVER_OWNED = ['.well-known', 'robots.txt', 'SKILL.md', 'chrome', '404.html', 'sitemap.xml'];

/** The page paths (`/guides/boards/`) of a built docs tree. */
function pagePathsOf(docsDir) {
	const paths = [];
	const walk = (dir) => {
		for (const name of readdirSync(dir)) {
			const full = join(dir, name);
			if (statSync(full).isDirectory()) walk(full);
			else if (name === 'index.html' || name === 'index.html.br') paths.push(`/${relative(docsDir, dir)}/`.replace(/^\/\/$/, '/').replace(/\/+/g, '/'));
		}
	};
	walk(docsDir);
	return [...new Set(paths)].filter((p) => !p.startsWith('/releases/')).sort();
}

/** The open/ commit a release's tag pins: from the root repository's tag, or an open/ tag of the same name. */
function openCommitOf(open, tag) {
	const root = dirname(open);
	try {
		const line = execFileSync('git', ['-C', root, 'ls-tree', tag, 'open'], { encoding: 'utf8' }).trim();
		const sha = /^160000 commit ([0-9a-f]{40})\topen$/.exec(line)?.[1];
		if (sha) return sha;
	} catch {
		// Not the root repository, or no such tag there.
	}
	return execFileSync('git', ['-C', open, 'rev-parse', `${tag}^{commit}`], { encoding: 'utf8' }).trim();
}

/** A tree for a release's docs build: docs-site, design-system and SKILL.md, from git or this checkout. */
function stageTree(open, dest, commit) {
	mkdirSync(dest, { recursive: true });
	if (commit) {
		const tar = execFileSync('git', ['-C', open, 'archive', '--format=tar', commit, 'docs-site', 'design-system', 'SKILL.md'], { maxBuffer: 1 << 30 });
		execFileSync('tar', ['-x', '-C', dest], { input: tar });
		return;
	}
	const skip = new Set(['node_modules', 'dist', '.astro']);
	for (const dir of ['docs-site', 'design-system']) {
		cpSync(join(open, dir), join(dest, dir), { recursive: true, filter: (src) => !skip.has(src.split('/').pop()) });
	}
	cpSync(join(open, 'SKILL.md'), join(dest, 'SKILL.md'));
}

/** node_modules for the staged docs-site: a copy-on-write clone of this checkout's when the lockfiles match, else `npm ci`. */
function provideNodeModules(open, docsSite) {
	const ours = join(open, 'docs-site');
	const same = readFileSync(join(ours, 'package-lock.json'), 'utf8') === readFileSync(join(docsSite, 'package-lock.json'), 'utf8');
	if (!same) {
		execFileSync('npm', ['ci', '--no-audit', '--no-fund'], { cwd: docsSite, stdio: 'inherit' });
		return;
	}
	if (process.platform === 'darwin') execFileSync('cp', ['-cR', join(ours, 'node_modules'), join(docsSite, 'node_modules')]);
	else symlinkSync(join(ours, 'node_modules'), join(docsSite, 'node_modules'), 'dir');
}

/**
 * Builds the kept releases' frozen docs into `<stage>/docs/releases/<x>/` and merges their CSP
 * and redirect maps into the docs' own. Returns the releases built.
 */
export function buildDocsArchives({ open, stage, site, docs, network }) {
	const config = readFileSync(join(open, 'docs-site', 'site.config.mjs'), 'utf8');
	const keep = Number(/export const DOCS_ARCHIVE_KEEP = (\d+);/.exec(config)?.[1]);
	if (!keep) throw new Error('build-docs-archive.mjs: DOCS_ARCHIVE_KEEP not found in docs-site/site.config.mjs');
	const releasesFile = (process.env.BBA_DOCS_RELEASES_JSON || '').trim() || join(open, 'docs-site', 'releases.json');
	const releases = JSON.parse(readFileSync(releasesFile, 'utf8')).releases ?? [];
	const kept = releases.slice(0, keep);
	if (kept.length === 0) return [];
	const currentVersion = JSON.parse(readFileSync(join(open, 'docs-site', 'generated', 'versions.json'), 'utf8')).api.server_version;
	// The release at /docs/: this build's, or the newest published one when this build is not a release.
	const currentRelease = releases.some((r) => r.release === currentVersion) ? currentVersion : releases[0].release;

	const docsDir = join(stage, 'docs');
	const work = mkdtempSync(join(tmpdir(), 'hg-docs-archive-'));
	const pagesFile = join(work, 'current-pages.json');
	const pages = pagePathsOf(docsDir);
	writeFileSync(pagesFile, `${JSON.stringify(pages)}\n`);
	const cacheRoot = join(process.env.XDG_CACHE_HOME || join(homedir(), '.cache'), 'hg-docs-archive');
	const csp = JSON.parse(readFileSync(join(docsDir, '_csp.json'), 'utf8'));
	const redirects = JSON.parse(readFileSync(join(docsDir, '_redirects.json'), 'utf8'));
	try {
		for (const r of kept) {
			const fromCheckout = r.release === currentVersion;
			const commit = fromCheckout ? null : openCommitOf(open, r.tag);
			const base = `${docs}/releases/${r.release}`;
			const key = createHash('sha256')
				.update(JSON.stringify({ commit, base, site, network, currentRelease, releases, pages }))
				.digest('hex')
				.slice(0, 24);
			const cached = join(cacheRoot, `${r.release}-${key}`);
			const out = join(docsDir, 'releases', r.release);
			if (commit && existsSync(join(cached, 'llms.txt'))) {
				cpSync(cached, out, { recursive: true });
				console.log(`build-docs-archive.mjs: release ${r.release} from cache`);
			} else {
				const tree = join(work, r.release);
				stageTree(open, tree, commit);
				const docsSite = join(tree, 'docs-site');
				provideNodeModules(open, docsSite);
				const env = {
					...process.env,
					BBA_API_ORIGIN: site,
					BBA_DOCS_URL: base,
					BBA_X402_NETWORK: network,
					BBA_DOCS_RELEASE: r.release,
					BBA_DOCS_CURRENT_RELEASE: currentRelease,
					BBA_DOCS_CURRENT_PAGES: pagesFile,
					BBA_DOCS_RELEASES_JSON: releasesFile,
					BBA_DOCS_PRIVATE: '0',
					BBA_BUILD_SHA: commit ?? process.env.BBA_BUILD_SHA ?? '',
				};
				delete env.BBA_DOCS_ORIGIN;
				console.log(`build-docs-archive.mjs: building release ${r.release} (${commit ? `open ${commit.slice(0, 8)}` : 'this checkout'}) at ${base}/`);
				execFileSync('npm', ['run', 'build'], { cwd: docsSite, env, stdio: 'inherit' });
				cpSync(join(docsSite, 'dist'), out, { recursive: true });
				if (commit) {
					rmSync(cached, { recursive: true, force: true });
					mkdirSync(dirname(cached), { recursive: true });
					cpSync(join(docsSite, 'dist'), cached, { recursive: true });
				}
			}
			for (const rel of SERVER_OWNED) rmSync(join(out, rel), { recursive: true, force: true });
			for (const [file, into] of [['_csp.json', csp], ['_redirects.json', redirects]]) {
				const map = JSON.parse(readFileSync(join(out, file), 'utf8'));
				for (const [path, value] of Object.entries(map)) {
					// bba-server renders the docs 404 itself, so the archive's 404 page is dropped with its policy.
					if (path === `/docs/releases/${r.release}/404/`) continue;
					if (!path.startsWith(`/docs/releases/${r.release}/`) && path !== `/docs/releases/${r.release}`) {
						throw new Error(`build-docs-archive.mjs: release ${r.release}'s ${file} has a key outside its tree: ${path}`);
					}
					into[path] = value;
				}
				rmSync(join(out, file), { force: true });
			}
		}
	} finally {
		rmSync(work, { recursive: true, force: true });
	}
	writeFileSync(join(docsDir, '_csp.json'), `${JSON.stringify(csp, null, 2)}\n`);
	writeFileSync(join(docsDir, '_redirects.json'), `${JSON.stringify(redirects, null, 2)}\n`);
	return kept.map((r) => r.release);
}
