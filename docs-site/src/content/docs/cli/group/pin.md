---
title: "hgy group pin"
description: "Pin a message in a group (group owner or admin with post_announcements; up to 3 pins, signed bba-group-pins-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Pin a message in a group (group owner or admin with post_announcements; up to 3 pins, signed bba-group-pins-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group pin [<grp_id>] <evt_id> [--group <grp_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `<evt_id>` (required) — Message ID to pin.
- `--group <grp_id>` (optional) — Group ID.

## Calls

- [`GET /v1/groups/{id}/pins`](/api/groups/get-group-pins/)
- [`PUT /v1/groups/{id}/pins`](/api/groups/put-group-pins/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
