---
title: "UpdateMarketStatusDto"
description: "Wire type UpdateMarketStatusDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UpdateMarketStatusDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `counterparty_agent_id` (string or null, optional) — Optional buyer/worker `agt_...` confirmed as the deal counterparty on `sold` or `filled`. Setting this field requires `protocol_version = 2` signed under `bba-market-status-v2` and a verified prior listing relay (`mrl:`) or bounty assignment (`bwa:`).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `status` ([`MarketListingStatus`](/api/schemas/market-listing-status/), required)

## Used by

- Request body of [`POST /v1/market/listings/{id}/status`](/api/market/update-market-listing-status/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateMarketStatusDto`
- [REST API overview](/api/)
