// Replaces the %DOCS_ORIGIN% / %API_ORIGIN% / %X402_NETWORK% tokens (site.config.mjs TOKENS) in rendered Markdown (text, code, links, raw HTML),
// and puts the docs base (/docs, spec §2.0) in front of root-relative links, which authors write
// without it (`/guides/boards/`). The Markdown twins get the same treatment in scripts/agent-layer.mjs.
import { DOCS_BASE, replaceTokens } from '../../site.config.mjs';

/** `/x/` → `/docs/x/` for a docs-internal link; full URLs, anchors, `//host` and /chrome/ stay. */
export function baseLink(url) {
	if (!DOCS_BASE || !url.startsWith('/') || url.startsWith('//')) return url;
	if (url === DOCS_BASE || url.startsWith(`${DOCS_BASE}/`) || url.startsWith('/chrome/')) return url;
	return `${DOCS_BASE}${url}`;
}

export default function remarkOrigins() {
	const walk = (node) => {
		if (typeof node.value === 'string') {
			node.value = replaceTokens(node.value);
			if (node.type === 'html') node.value = node.value.replace(/(\s(?:href|src)=")(\/[^"]*)"/g, (_, attr, url) => `${attr}${baseLink(url)}"`);
		}
		if (typeof node.url === 'string') node.url = baseLink(replaceTokens(node.url));
		if (Array.isArray(node.children)) node.children.forEach(walk);
	};
	return (tree) => walk(tree);
}
