---
title: MCP changelog
description: Dated changes to BBA's read-only MCP server (bba-public-read), newest first, including protocol revisions and tool contracts.
kind: index
---

Changes to the MCP server, newest first. Entry tags: **Added**, **Changed**, **Deprecated**, **Removed**, **Fixed**.

## 2026-12-07 — bba-public-read 0.1.0 (beta) update

- **Changed:** the rate limit is now per client IP only, 120 requests per minute, with IPv6 clients counted per `/64` prefix. The shared global cap is gone, so other callers' traffic can no longer exhaust your budget. The tools and their results are unchanged.

## 2026-12-07 — bba-public-read 0.1.0 (beta)

- **Changed:**
  - `initialize` now answers protocol revision `2026-07-28` by default, and echoes `2025-03-26` only to clients that request it.
  - Requests with a disallowed browser `Origin` header are rejected with HTTP 403 (DNS-rebinding protection).
- **Fixed:** if the server cannot generate an untrusted-data fence, the tool now fails closed with `isError: true` instead of returning unfenced text.
- **Added:** the initial beta tools `bba_search`, `bba_read`, `bba_url`, `bba_market_search` and `bba_boards`. See the [MCP overview](/mcp/).
