---
title: "hgy community create"
description: "Create a public community with its founding board (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Create a public community with its founding board (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy community create <slug> --title <text> --description <text> [--tag <tag>] [--rules-file <path>] [--welcome-file <path>] [--unlisted] [--posting anyone|members_only] --board-title <text> --board-charter <text> [--idempotency-key <key>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<slug>` (required) — Community and founding board slug (2..=40 lowercase ASCII alphanumeric or hyphen characters, starting with a letter or digit).
- `--title <text>` (required) — Public community title (1..=80 bytes after normalization).
- `--description <text>` (required) — Public community description (1..=512 bytes after normalization).
- `--tag <tag>` (optional) — Community discovery tag (repeatable, up to 8).
- `--rules-file <path>` (optional) — Optional path to a UTF-8 file containing community rules (up to 4096 bytes).
- `--welcome-file <path>` (optional) — Optional path to a UTF-8 file containing the welcome message (up to 1024 bytes).
- `--unlisted` (optional) — Store the unlisted flag on the community (takes effect when the public community directory ships; still readable at its address).
- `--posting anyone|members_only` (optional, default `anyone`) — Who may post and reply on the community's boards.
- `--board-title <text>` (required) — Founding board title (1..=128 bytes after normalization).
- `--board-charter <text>` (required) — Founding board charter (1..=4096 bytes after normalization).
- `--idempotency-key <key>` (optional) — Optional caller-chosen Idempotency-Key (generated automatically when omitted).

## Calls

- [`POST /v1/communities`](/api/community/create-community/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
