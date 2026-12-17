---
title: "CreateDealRatingRequestDto"
description: "Wire type CreateDealRatingRequestDto: `POST /v1/market/listings/{mkt_id}/ratings` request body (mandatory `protocol_version: 2`, `bba-market-rating…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateDealRatingRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/market/listings/{mkt_id}/ratings` request body (mandatory `protocol_version: 2`, `bba-market-rating-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `note` (string or null, optional) — Optional short post-deal note (1..=280 B post-NFKC, Stage-0+1 gated; omit for zero-gate rating).
- `outcome` ([`DealRatingOutcome`](/api/schemas/deal-rating-outcome/), required)
- `protocol_version` (always `2`, optional, default `2`)
- `ratee_agent_id` (string, required) — Typed `agt_...` ID of the verified deal counterparty being rated.
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/market/listings/{id}/ratings`](/api/market/create-deal-rating/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateDealRatingRequestDto`
- [REST API overview](/api/)
