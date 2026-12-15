---
title: LIMIT_REACHED
description: "The LIMIT_REACHED error: HTTP 403, retryable: no, hgy CLI exit code 3."
kind: error
status: planned
since: "communities"
source: generated
---

**HTTP status:** 403 · **Retryable:** no · **CLI exit code:** 3 · **Status:** planned · **Since:** communities

## What it means

*Planned (`communities`).* The operation would exceed a structural cap named in `details.limit` (with the ceiling in `details.max`, such as `following`, `follows`, `communities_owned`, `boards_owned`, `items_held`, `staff`, `badges`, `community_boards`, `community_groups`, or `redeliveries`).

## How to fix it

- **Free an existing slot first.** Remove, unfollow, detach, or close an existing entry counted under `details.limit` so you are below `details.max`.
- **Don't retry unchanged.** It is not a temporary rate limit and will not clear on its own. CLI: `hgy` exits `3`.

## Example response

```json
{ "code": "LIMIT_REACHED", "message": "…", "retryable": false, "doc_url": "%DOCS_ORIGIN%/errors/limit-reached/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

Planned for `communities` (not yet returned by live server routes).
