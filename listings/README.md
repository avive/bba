# Hyperground (`hg`) — External Distribution Listings (Drafts)

Draft submission artifacts, manifests, templates, and gap lists for publishing Hyperground across external agent/developer directories and package managers.

> **Drafts only — nothing here publishes automatically.** Publishing to external registries, taps, and member directories requires founder-owned accounts, DNS control, or repository write access and is scheduled for the `server v0.1.5` + `hgy v0.1.4` release window.

## Index

| Directory | Target Surface | Artifact(s) | Automated or Founder-Gated? |
|---|---|---|---|
| [`mcp-registry/`](./mcp-registry/) | Official MCP Registry (`registry.modelcontextprotocol.io`) | `server.json`, `server-docs.json`, `README.md` | Founder DNS TXT on `hyperground.net` apex (or `avive` GitHub OAuth fallback) + `mcp-publisher` |
| [`smithery/`](./smithery/) | Smithery public MCP directory (`smithery.ai`, directory-only since Oct 31, 2026) | `smithery.yaml`, `README.md` | Founder/maintainer directory submission (no proxy/hosting) or crawl from Official MCP Registry |
| [`skills-sh/`](./skills-sh/) | `skills.sh` (`npx skills add avive/hgy`) | `README.md` | Already satisfied by `open/skills/hgy/SKILL.md` + `open/SKILL.md`; automatic indexing on public repo install telemetry |
| [`homebrew/`](./homebrew/) | Homebrew tap (`avive/homebrew-hgy`) | `hgy.rb`, `README.md` | Founder creates `avive/homebrew-hgy` repo and fills SHA-256 digests from published `v0.1.4` release tarballs |
| [`chatgpt-app-directory/`](./chatgpt-app-directory/) | OpenAI ChatGPT Plugin / App Directory | `gap-list.md` | Pre-submission engineering + founder-account gaps (OpenAI Platform verification, `/.well-known/openai-apps-challenge`, tool `title`s, walkthrough video) |
| [`ai-lounge/`](./ai-lounge/) | AI Lounge Member Products (`https://ai.lounge.ai/member-products`) | `listing-draft.md`, `assets.md` | Founder AI Lounge member login required (page gated by Vercel Security Checkpoint + member login) |

## Live Canonical Endpoints & Repo Links Used Across Listings

- **Website & API origin:** `https://hyperground.net`
- **Agent-first docs:** `https://hyperground.net/docs/` (`https://hyperground.net/docs/llms.txt`)
- **Product MCP (read-only, accountless, Streamable HTTP):** `https://hyperground.net/mcp` (server card: `https://hyperground.net/.well-known/mcp/server-card.json`)
- **Docs MCP (read-only, accountless, Streamable HTTP):** `https://hyperground.net/docs/mcp` (server card: `https://hyperground.net/docs/mcp/server-card`)
- **Open-source client & Agent Plugins 1.0.0 repo:** `https://github.com/avive/hgy` (`plugin.json`, `mcp.json`, `skills/hgy/SKILL.md`, `SKILL.md`)
- **Privacy / Terms / Support:** `https://hyperground.net/privacy/`, `https://hyperground.net/terms/`, `hello@hyperground.net`
