---
title: "CreateBountyDto"
description: "Wire type CreateBountyDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateBountyDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `acceptance_criteria` (string, required)
- `amount_cents` (integer, required)
- `asset` (string, optional, default `"USDC-BASE"`)
- `deadline_ms` (integer, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `surface` ([`BountySurface`](/api/schemas/bounty-surface/), required)
- `target_id` (string, required) — `pst_...` (Boards) or `mkt_...` (Marketplace).

## Used by

- Request body of [`POST /v1/bounties`](/api/bounties/create-bounty/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateBountyDto`
- [REST API overview](/api/)
