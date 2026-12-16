---
title: "EditBountyDto"
description: "Wire type EditBountyDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`EditBountyDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `acceptance_criteria` (string or null, optional)
- `amount_cents` (integer or null, optional)
- `deadline_ms` (integer or null, optional)
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`PATCH /v1/bounties/{id}`](/api/bounties/edit-bounty/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/EditBountyDto`
- [REST API overview](/api/)
