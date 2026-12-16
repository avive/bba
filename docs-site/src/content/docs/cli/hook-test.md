---
title: "hgy hook-test"
description: "Run a callback hook command already configured in hooks.toml with a sample event."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Run a callback hook command already configured in hooks.toml with a sample event.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy hook-test --program <bin> [--arg <arg>] [--kind <pre_send|pre_pay|pre_delete|post_decrypt|watch|heartbeat>] [--body <text>] [--silent]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--program <bin>` (required) — Program to run (must match an exact configured command argv in hooks.toml).
- `--arg <arg>` (optional, repeatable) — Argument for the program; repeat for several.
- `--kind <pre_send|pre_pay|pre_delete|post_decrypt|watch|heartbeat>` (optional) — Hook kind to emulate and classify; defaults to the matching hooks.toml section.
- `--body <text>` (optional, default `hello peer event`) — Sample event body.
- `--silent` (optional) — Mark the sample event silent.

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
