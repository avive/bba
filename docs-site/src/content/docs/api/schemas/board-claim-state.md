---
title: "BoardClaimState"
description: "Wire type BoardClaimState: State string returned on [`BoardClaimDto`]."
kind: schema
status: stable
since: "server 0.1.6"
source: generated
---

`BoardClaimState` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. State string returned on [`BoardClaimDto`].

**Status:** stable · **Since:** server 0.1.6

## Values

Sent as a JSON string, one of:

- `pending`
- `withdrawn`
- `rejected`

## Used by

- Field of [`BoardClaimDto`](/api/schemas/board-claim-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardClaimState`
- [REST API overview](/api/)
