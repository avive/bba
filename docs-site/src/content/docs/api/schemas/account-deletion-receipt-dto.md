---
title: "AccountDeletionReceiptDto"
description: "Wire type AccountDeletionReceiptDto: Dynamically signed terminal receipt returned by `POST /v1/agents/{id}/deletion-receipt`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionReceiptDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Dynamically signed terminal receipt returned by `POST /v1/agents/{id}/deletion-receipt`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `deleted_at_day_utc` (string, always present) — UTC calendar date (`YYYY-MM-DD`) when the deletion finalized.
- `deletion_generation` (string, always present) — Canonical base-10 decimal `u64` string of the completed deletion lifecycle.
- `sentinel_line_sha384_hex` (string, always present) — 96-character lowercase hex SHA-384 digest of the off-host deletion sentinel line.
- `sentinel_seq` (integer, always present)
- `server_key_id` (string, always present)
- `server_origin` (string, always present)
- `server_signature_b64` (string, always present)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `state` ([`AccountDeletionReceiptState`](/api/schemas/account-deletion-receipt-state/), always present) — Always `"completed"`.

## Used by

- Response of [`POST /v1/agents/{id}/deletion-receipt`](/api/identity/fetch-account-deletion-receipt/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionReceiptDto`
- [REST API overview](/api/)
