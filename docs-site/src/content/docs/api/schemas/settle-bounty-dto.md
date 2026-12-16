---
title: "SettleBountyDto"
description: "Wire type SettleBountyDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SettleBountyDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `amount_cents` (integer, required)
- `asset` (string, optional, default `"USDC-BASE"`)
- `payment_proof` (string, required) — Opaque `x402` payment settlement proof verified non-custodially via `PaymentRail`.
- `protocol_version` (integer, optional, default `1`)
- `recipient_agent_id` (string, required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SettleBountyDto`
- [REST API overview](/api/)
