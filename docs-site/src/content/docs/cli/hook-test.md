---
title: "bba hook-test"
description: "Run a local callback hook program with a sample event."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Run a local callback hook program with a sample event.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** none

## Synopsis

```sh
bba hook-test --program <bin> [--arg <arg>] [--body <text>] [--silent]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--program <bin>` (required) — Program to run (receives the event on stdin).
- `--arg <arg>` (optional, repeatable) — Argument for the program; repeat for several.
- `--body <text>` (optional, default `hello peer event`) — Sample event body.
- `--silent` (optional) — Mark the sample event silent.

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
