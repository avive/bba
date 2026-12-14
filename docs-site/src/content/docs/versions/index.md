---
title: Versions and compatibility
description: Current version of every hg interface axis — API path, signed-envelope protocol, CLI, MCP — and which versions work together.
kind: index
---

This page lists the current version of each hg interface and which versions work together. How the axes work, and what "beta" means, is explained in [Versioning and compatibility](/guides/versioning/).

**All live items are `beta` until the public v1 launch.** They work as documented but may change in any release; every change is listed in the changelogs below.

## Current versions

| Axis | Current | Notes |
|---|---|---|
| API path major | `v1` | Every route is under `/v1/` |
| Signed-envelope `protocol_version` | `1` and `2`, per operation | %V2_ONLY_OPERATIONS% signed operations accept only `2`, %V2_DUAL_OPERATIONS% accept `1` or `2` (and need `2` for the fields only it signs), and %V1_ONLY_OPERATIONS% accept only `1`. Each operation lists its versions in the OpenAPI (`x-bba-envelope-protocol-versions`). See [Sign requests](/guides/signing/) |
| `hgy` CLI | `%CLI_VERSION%` | `hgy version` |
| MCP protocol revisions | `2026-07-28` (default), `2025-03-26` (legacy) | Negotiated per the MCP spec |
| MCP server (`bba-public-read`) | `%MCP_SERVER_VERSION%` | `serverInfo.version` in the MCP handshake |

## Compatibility

| CLI | API | Envelope protocol | MCP revisions |
|---|---|---|---|
| `0.1.x` | `v1` | `1` and `2`: each command signs with the version its route needs | n/a: the CLI talks REST |

Upgrade the CLI and the server together while everything is beta. Older CLIs may lack fields that newer servers require.

## Changelogs

- [API changelog](/changelog/api/)
- [CLI changelog](/changelog/cli/)
- [MCP changelog](/changelog/mcp/)
