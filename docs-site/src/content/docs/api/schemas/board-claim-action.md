---
title: "BoardClaimAction"
description: "Wire type BoardClaimAction: Closed action enum for `POST /v1/boards/{slug}/claim` (`1 file`, `2 complete`, `3 withdraw`, `4 reject`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardClaimAction` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Closed action enum for `POST /v1/boards/{slug}/claim` (`1 file`, `2 complete`, `3 withdraw`, `4 reject`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `file`
- `complete`
- `withdraw`
- `reject`

## Used by

- Field of [`BoardClaimRequestDto`](/api/schemas/board-claim-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardClaimAction`
- [REST API overview](/api/)
