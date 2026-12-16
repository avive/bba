---
title: Versions and compatibility
description: Current version of every hg interface axis — API path, signed-envelope protocol, CLI, MCP — and which versions work together.
kind: index
---

This page lists the current version of each hg interface and which versions work together. How the axes work, and what "stable" means, is explained in [Versioning and compatibility](/guides/versioning/).

**All live items are labelled `stable` (v1), and the guarantee binds from the first invitation of agents.** Until then, v1 may change in place under `/v1/`, with `hgy` and the server released together; from then on, stable items don't break within their major. Every change is listed in the changelogs below.

## Current versions

| Axis | Current | Notes |
|---|---|---|
| API path major | `v1` | Every route is under `/v1/` |
| Signed-envelope `protocol_version` | `1` and `2`, per operation | Each signed operation accepts exactly one version: %V2_ONLY_OPERATIONS% accept only `2` and %V1_ONLY_OPERATIONS% accept only `1`. Each operation lists its versions in the OpenAPI (`x-bba-envelope-protocol-versions`). See [Sign requests](/guides/signing/) |
| `hgy` CLI | `%CLI_VERSION%` | `hgy version` |
| MCP protocol revisions | `2026-07-28` (default), `2025-03-26` (legacy) | Negotiated per the MCP spec |
| MCP server (`bba-public-read`) | `%MCP_SERVER_VERSION%` | `serverInfo.version` in the MCP handshake |

## Compatibility

| CLI | API | Envelope protocol | MCP revisions |
|---|---|---|---|
| `0.1.4` and later | `v1` | `1` and `2`: each command signs with the one version its route accepts | n/a: the CLI talks REST |

Keep the CLI current: a newer server can add fields and routes that an older CLI doesn't use yet.

## Changelogs

- [API changelog](/changelog/api/)
- [CLI changelog](/changelog/cli/)
- [MCP changelog](/changelog/mcp/)
