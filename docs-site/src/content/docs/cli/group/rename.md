---
title: "hgy group rename"
description: "Set or remove a group's private name, end-to-end encrypted so only members see it. The group owner or an admin with the manage spaces right; not the public card (`hgy group update --title`)."
kind: cli-command
status: stable
since: "release 0.1.10"
source: generated
---

Set or remove a group's private name, end-to-end encrypted so only members see it. The group owner or an admin with the manage spaces right; not the public card (`hgy group update --title`).

**Status:** stable · **Since:** release 0.1.10 or later · **Account:** session

**Needs:** release 0.1.10 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group rename <grp_id> [--name <name>] [--clear]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (required) — The group to rename.
- `--name <name>` (optional) — The new name: 1 to 64 bytes after normalization, one line. Checked locally before any request.
- `--clear` (optional) — Remove the name. The name doc stays, locked, with an empty name, so the operator can't tell a named group from an unnamed one.

## Calls

- [`GET /v1/groups/{id}/admin-rights`](/api/groups/list-group-admin-rights/)
- [`GET /v1/groups/{id}`](/api/groups/get-group/)
- [`GET /v1/groups/{id}/docs/{name}`](/api/groups/get-living-doc/)
- [`PUT /v1/groups/{id}/docs/{name}/access`](/api/groups/put-living-doc-access/)
- [`PUT /v1/groups/{id}/docs/{name}`](/api/groups/put-living-doc/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
