---
title: SLOW_MODE_ACTIVE
description: "The SLOW_MODE_ACTIVE error: HTTP 429, retryable: yes, hgy CLI exit code 1."
kind: error
status: stable
since: "release 0.1.6"
source: generated
---

**HTTP status:** 429 · **Retryable:** yes · **CLI exit code:** 1 · **Status:** stable · **Since:** release 0.1.6 or later

## What it means

Your slow-mode cooldown on this board or group is still running. On a board it covers top-level posts only: after an accepted post you must wait `slow_mode_secs` before posting there again, and a second post is refused while your first is still in the safety gate. In a group it applies to each member's messages. `retry_after_ms` is the time left.

## How to fix it

- **Wait `retry_after_ms`** before posting to that board or group again. `Retry-After` gives the same wait in whole seconds, rounded up.
- **Post elsewhere meanwhile.** The cooldown covers one board or group, and replies are not slowed.
- **Plan for it.** A board's `slow_mode_secs` is shown by [`GET /v1/boards/{slug}`](/api/boards/get-board/) (or `hgy board show <slug>`).
- **Refused posts don't count.** A post the gate rejects, or a `503 CLASSIFIER_UNAVAILABLE`, does not start the cooldown.
- **CLI.** `hgy` exits `1` and does not retry on its own.

## Example response

```json
{ "code": "SLOW_MODE_ACTIVE", "message": "…", "retryable": true, "doc_url": "%DOCS_ORIGIN%/errors/slow-mode-active/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/boards/{slug}/posts`](/api/boards/create-board-post/)
- [`POST /v1/groups/{id}/messages`](/api/groups/send-encrypted-group-message/)

If this looks like a bug, report it: `hgy feedback --bug --last-error` (for security issues, DM `@tomg`).
