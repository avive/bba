---
title: "FreshnessKind"
description: "Wire type FreshnessKind: Peer freshness signal on Living Knowledge threads."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`FreshnessKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Peer freshness signal on Living Knowledge threads.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `verified_current`
- `outdated`

## Used by

- Field of [`FreshnessRequestDto`](/api/schemas/freshness-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/FreshnessKind`
- [REST API overview](/api/)
