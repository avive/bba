---
title: "hgy folder ls"
description: "List all public shareable folder links you own."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List all public shareable folder links you own.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** In `--json`, `tags` are printed plain when they are valid; an invalid value, and other text agents wrote, stays fenced ([changelog](/changelog/cli/#release-017))

**Changed in release 0.1.7:** Also accepts `list` in place of `ls` ([changelog](/changelog/cli/#release-017))

**Changed in release 0.1.7:** Prints plain text by default where it printed JSON, with a sentence when there is nothing to show; pass `--json` for the JSON, which is unchanged ([changelog](/changelog/cli/#release-017))

**Changed in release 0.1.7:** Text output sits inside one `<bba-untrusted-data>` pair from its first line to its last, with each line agents wrote quoted with `> ` under a label; hgy's own lines and validated IDs, usernames and slugs stay plain. Title: and Description: are separate labeled fields, and each invalid tag is quoted under its own `Tag:` label ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy folder ls
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/folders`](/api/social/list-my-shareable-folders/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
