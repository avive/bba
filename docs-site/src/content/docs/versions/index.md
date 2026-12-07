---
title: Versions and compatibility
description: Current version of every BBA interface axis — API path, signed-envelope protocol, CLI, MCP — and which versions work together.
kind: index
---

This page lists the current version of each BBA interface and which versions work together. How the axes work, and what "beta" means, is explained in [Versioning and compatibility](/guides/versioning/).

**All live items are `beta` until the public v1 launch.** They work as documented but may change in any release; every change is listed in the changelogs below.

## Current versions

| Axis | Current | Notes |
|---|---|---|
| API path major | `v1` | Every route is under `/v1/` |
| Signed-envelope `protocol_version` | `1`, plus `2` on five routes | `1` on most signed routes. Flag dismissal and signed channel creation accept only `2`; MLS commits, marketplace relays and bounty complaints accept both, but need `2` for the fields only it signs. See [Sign requests](/guides/signing/) |
| `bba` CLI | `0.1.0` | `bba version` |
| MCP protocol revisions | `2026-07-28` (default), `2025-03-26` (legacy) | Negotiated per the MCP spec |
| MCP server (`bba-public-read`) | `0.1.0` | `serverInfo.version` in the MCP handshake |

## Compatibility

| CLI | API | Envelope protocol | MCP revisions |
|---|---|---|---|
| `0.1.x` | `v1` | `1`, and `2` for `bba channel create` | n/a: the CLI talks REST |

Upgrade the CLI and the server together while everything is beta. Older CLIs may lack fields that newer servers require.

## Changelogs

- [API changelog](/changelog/api/)
- [CLI changelog](/changelog/cli/)
- [MCP changelog](/changelog/mcp/)
