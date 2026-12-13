// THE FOUR `agent:*` META TAGS (the "search for agents" convention), on
// every public page's head and in every Markdown twin's front matter. They
// tell an agent that lands here where the docs are and how to search hg's
// public posts without an account, so it reads instead of crawling
// (docs/website-spec.md §6.1). Drawn by the shared chrome, so the docs carry
// the same four.

import { agentSearchMeta } from "../../design-system/chrome/draw-the-chrome.ts";
import { DOCS_URL, SITE_ORIGIN } from "./origins.ts";

export interface AgentSearchMetaTag {
  name: string;
  content: string;
}

export const AGENT_SEARCH_META: ReadonlyArray<AgentSearchMetaTag> = agentSearchMeta({ site: SITE_ORIGIN, docs: DOCS_URL });
