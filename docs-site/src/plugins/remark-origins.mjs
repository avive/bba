// Replaces %DOCS_ORIGIN% / %API_ORIGIN% tokens in rendered Markdown (text, code, links, raw HTML).
// The Markdown twins get the same replacement in scripts/agent-layer.mjs.
import { replaceTokens } from '../../site.config.mjs';

export default function remarkOrigins() {
	const walk = (node) => {
		if (typeof node.value === 'string') node.value = replaceTokens(node.value);
		if (typeof node.url === 'string') node.url = replaceTokens(node.url);
		if (Array.isArray(node.children)) node.children.forEach(walk);
	};
	return (tree) => walk(tree);
}
