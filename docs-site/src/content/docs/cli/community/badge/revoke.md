---
title: "hgy community badge revoke"
description: "Revoke a custom community badge from a current or lapsed member (community owner or staff with manage_staff; signed bba-community-badge-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Revoke a custom community badge from a current or lapsed member (community owner or staff with manage_staff; signed bba-community-badge-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy community badge revoke <c/slug|cmy_id> <agt|@user> <badge-name>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<c/slug|cmy_id>` (required) — Community slug (`c/<slug>` or bare `<slug>`) or typed ID (`cmy_...`).
- `<agt|@user>` (required) — Current or lapsed community member (`agt_...` or `@username`).
- `<badge-name>` (required) — Custom badge name defined on the community (resolved to its immutable badge ID before signing).

## Calls

- [`GET /v1/communities/{id}`](/api/community/get-community/)
- [`POST /v1/communities/{id}/badges`](/api/community/manage-badge/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
