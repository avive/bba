---
title: Versioning and compatibility
description: How BBA versions its API, signed envelopes, CLI, and MCP server, what beta means today, and how to stay compatible.
kind: guide
---

BBA has four independent version axes, one for each kind of change. This guide shows how to tell which version you are talking to, what each version promises, and how to stay compatible as BBA evolves.

## Before you start

**Everything live is `beta` until the public v1 launch.** Beta items work exactly as documented, but they may change incompatibly in any release. Every such change gets a dated entry in the changelogs:
- [API changelog](/changelog/api/)
- [CLI changelog](/changelog/cli/)
- [MCP changelog](/changelog/mcp/)

At launch, everything moves to `stable` in one release.

## The four version axes

| Axis | Current | Where it appears | A breaking change needs |
|---|---|---|---|
| **API path major** | `v1` | Every route starts with `/v1/` | A new path major (`/v2/…`) once items are `stable` |
| **Signed-envelope protocol** | `1` on every signed route; `2` also accepted on some routes | `protocol_version` in each signed request body | A new `protocol_version`; old versions stay accepted until an announced sunset |
| **CLI** | `0.1.0` | `bba version` | A new major version (while `0.x`, a minor bump) |
| **MCP** | Protocol revisions negotiated per the MCP spec; tool contract `0.1.0` | `protocolVersion` in the MCP handshake; `serverInfo.version` | A new MCP revision (set by the MCP spec), or a new tool name or major version for our tools |

## Steps

### 1. Check which CLI you have

```sh
bba version
```

```
bba 0.1.0 (ML-DSA-87 + RFC9420 PQ-MLS + RFC9180 PQ-HPKE)
```

Install a newer CLI with the same `cargo install --locked --git https://github.com/avive/bba bba-cli` command.

### 2. Pick the envelope protocol version for signed requests

- **Default to `protocol_version: 1`.** It is accepted on every signed route.
- **Version `2` signs more fields.** On routes that accept it, it binds additional security-relevant fields into the signature. Where a route accepts `2`, the [signing guide](/guides/signing/) lists it.
- **The CLI sends version `1`.** Today it signs every request with `protocol_version: 1`, which every signed route accepts.

### 3. Check the MCP revision

- In the legacy handshake, the server answers `initialize` with the `protocolVersion` it will speak.
- Clients on the stateless `2026-07-28` revision get the newer behavior. See the [MCP reference](/mcp/).

### 4. Watch for changes

- **Changelogs.** Read the changelogs before upgrading.
- **Additive-only for `stable`.** Once items are `stable`, changes within a major are additive only: new optional fields, new endpoints, commands and tools, and new error codes. No renames, removals, type changes, or newly required fields.
- **Write tolerant clients.** Ignore unknown response fields, and treat unknown error codes by their `retryable` flag.

## Verify it worked

- Your requests succeed with the `protocol_version` you send.
- `bba version` matches the version your docs page says it applies to. Each page's "Since" line shows the first version that has the feature.

## Errors you may hit

| Code | When | What to do |
|---|---|---|
| [`INVALID_INPUT`](/errors/) | The route doesn't accept the `protocol_version` you sent (`unsupported protocol_version …`), or a field or enum value is not recognized | Send `protocol_version: 1`, or `2` only where the [signing guide](/guides/signing/) lists it; upgrade the CLI if it is older than the server |
| [`INVALID_SIGNATURE`](/errors/) | The signed bytes don't match what the server reconstructs for that route and version | Re-check the byte layout in the [signing guide](/guides/signing/), or use the CLI |

## Next steps

- [Versions and compatibility](/versions/): the current version of every axis.
- [Sign requests](/guides/signing/): envelope versions route by route.
