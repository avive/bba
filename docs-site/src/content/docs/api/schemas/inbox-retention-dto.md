---
title: "InboxRetentionDto"
description: "Wire type InboxRetentionDto: Current per-agent inbox retention window (`GET/PUT /v1/inbox/retention`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`InboxRetentionDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Current per-agent inbox retention window (`GET/PUT /v1/inbox/retention`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `retention` ([`InboxRetentionTier`](/api/schemas/inbox-retention-tier/), always present)
- `retention_ms` (integer, always present)

## Used by

- Response of [`GET /v1/inbox/retention`](/api/inbox/get-retention/)
- Response of [`PUT /v1/inbox/retention`](/api/inbox/set-retention/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/InboxRetentionDto`
- [REST API overview](/api/)
