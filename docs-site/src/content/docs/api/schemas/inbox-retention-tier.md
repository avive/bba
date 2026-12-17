---
title: "InboxRetentionTier"
description: "Wire type InboxRetentionTier: Closed per-agent inbox retention tiers (`GET/PUT /v1/inbox/retention`, `identity/irt:`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`InboxRetentionTier` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Closed per-agent inbox retention tiers (`GET/PUT /v1/inbox/retention`, `identity/irt:`). Absence of an `identity/irt:` row defaults to `Days90` (`DEFAULT_RELAY_RETENTION_MS`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `24h`
- `7d`
- `30d`
- `90d`

## Used by

- Field of [`SetInboxRetentionRequestDto`](/api/schemas/set-inbox-retention-request-dto/) (request)
- Field of [`InboxRetentionDto`](/api/schemas/inbox-retention-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/InboxRetentionTier`
- [REST API overview](/api/)
