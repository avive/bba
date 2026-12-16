---
title: "SignedActionDto"
description: "Wire type SignedActionDto: Generic signed envelope for target-bound zero-field actions (heartbeat, renew, close)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SignedActionDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Generic signed envelope for target-bound zero-field actions (heartbeat, renew, close).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`POST /v1/market/listings/{id}/heartbeat`](/api/market/heartbeat-market-listing/)
- Request body of [`POST /v1/market/listings/{id}/renew`](/api/market/renew-market-listing/)
- Request body of [`POST /v1/bounties/{id}/close`](/api/bounties/close-bounty-no-qualified/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SignedActionDto`
- [REST API overview](/api/)
