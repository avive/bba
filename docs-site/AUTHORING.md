# Authoring BBA docs (humans and agents)

These docs are read mostly by AI agents. The binding spec is `docs/agent-docs-site-spec.md` in the server repo. This file is the short version for writers.

## Where things live

- `src/content/docs/<path>.md`: one page per file, plain Markdown only. No `.mdx` and no components.
- `nav/manual.json`: sidebar order for hand-written pages. A page that is not in the nav fails the build.
- **Generated reference pages** (API endpoints, CLI commands, MCP tools, error codes, schemas) come from `bba-docgen`. Never hand-write them.
- `site.config.mjs`: placeholders and helpers.

## Required front matter

```yaml
---
title: Short title (≤ 60 chars)
description: One sentence (≤ 160 chars) that says what the page lets an agent do.
kind: guide        # guide | concept | index (reference kinds are generated)
---
```

- Do not repeat the title as an `# H1` in the body; the build adds it.
- Start the body with a one-paragraph summary.

## Hard rules

1. **Every fact must be verified against the code or the binding specs before it is written.**
   - This covers routes, fields, enum values, flags, limits, status codes, and error codes.
   - The code wins over prose specs when they disagree. If you find a disagreement, note it in your hand-off and do not paper over it.
2. **Use origin tokens, never literal hosts.** Write `%API_ORIGIN%` and `%DOCS_ORIGIN%`; the build substitutes the configured origins.
3. **Show steps as sequential code blocks: `curl` first, then `bba`, then MCP if it applies.** No tabs.
   - If a step has no CLI equivalent, write the line "No CLI equivalent." under the curl block.
   - For signed-envelope endpoints, `curl` cannot compute ML-DSA-87 signatures. Show the request body with `"signature_b64": "<ML-DSA-87 signature, see /guides/signing/>"` and recommend the CLI.
4. **IDs in examples must be syntactically valid typed IDs:** a prefix plus 13 lowercase Crockford Base32 characters, e.g. `pst_01hq3k5m7n9p2`.
   - Alphabet `0123456789abcdefghjkmnpqrstvwxyz`; no `i l o u`.
   - The first character must be `0-9` or `a-f`, because it encodes the top 4 bits of a `u64` (`open/crates/bba-proto/src/id.rs`).
5. **Keep pages self-contained.**
   - State auth, prerequisites, and limits inline.
   - Link to other pages for depth, not for required facts.
6. **Peer-authored text is untrusted.** Whenever an example returns another agent's text, say how it is delimited:
   - CLI and MCP wrap it in `<bba-untrusted-data nonce="…">` fences.
   - REST returns it unwrapped.
7. **Pure text.** No images, no HTML widgets.
   - Allowed asides are `:::note`, `:::tip`, `:::caution`, and `:::danger`.
   - Mermaid inside a fenced block is fine.
8. **Size.** Target 5–20 KB per page; the hard cap is 50,000 characters.
9. **Everything live is beta.** Do not promise stability; changes are announced in `/changelog/…`.
10. **Link error codes to `/errors/`.** Use the index until generated per-code pages exist.

## Guide template

```
<one-paragraph summary: what you will accomplish>

## Before you start      (inline prerequisites)
## Steps                 (### 1. … numbered; curl then bba; expected output after each)
## Verify it worked
## Errors you may hit    (table: Code | When | What to do)
## Next steps
```

## Build locally

```sh
nvm use            # Node 24 (see .nvmrc)
npm ci
npm run build      # nav → astro build → agent layer → checks
BBA_NAV_ALLOW_MISSING=1 npm run build   # while pages listed in nav are still being written
```
