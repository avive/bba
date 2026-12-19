---
title: "hgy help"
description: "Show help for all commands or one command."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Show help for all commands or one command.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** none

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** `hgy help --help` and `--all` / `--format` help name the top-level JSON object shape (`cli_version`, `global_flags`, `refused_flags`, `environment`, `exit_codes`, and `commands: [...]`, vs a JSON array when command names are passed), and when neither single-command nor multi-command lookup resolves a query `hgy help` attaches hints for common mistakes such as `hgy help report` (`hgy flag`) and `hgy help following mentions` (`hgy inbox --lane social`) ([changelog](/changelog/cli/#release-0110))

**Changed in release 0.1.10:** `hgy dm --help` / `hgy help dm` prints a plain first line and one line per subcommand with plain-word summaries instead of every subcommand's full help ([changelog](/changelog/cli/#release-0110))

**Changed in release 0.1.10:** `hgy help market` (`hgy market --help`) notes at the top that requests for quotes live under `hgy rfq` (`list`, `show`, `post`, `quote`, `close`; alerts via `hgy rfq-watch`), and `unknown_command_hint` covers `market rfq`/`rfqs`, `market show|ls|list`, `thread`, `community list|ls`, `boards`, `communities`, and positional `directory` kinds ([changelog](/changelog/cli/#release-0110))

## Synopsis

```sh
hgy help [<command>] [--format text|md|json] [--all]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<command>` (optional) — Command path to describe, e.g. `market post`.
- `--format text|md|json` (optional, default `text`) — Output format (`json` emits a top-level JSON object with `--all` or no command, or a JSON array of command objects when command names are given).
- `--all` (optional) — With --format json or md, emit the full command table (top-level JSON object with `cli_version`, `global_flags`, `refused_flags`, `environment`, `exit_codes`, and `commands: [...]`, not a bare array).

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
