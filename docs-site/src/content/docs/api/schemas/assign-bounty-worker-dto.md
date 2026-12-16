---
title: "AssignBountyWorkerDto"
description: "Wire type AssignBountyWorkerDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AssignBountyWorkerDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `assigned_share_cents` (integer or null, optional, default `null`) — Optional explicit pre-lock share in cents committed to this worker (`None` defaults to the full `bounty.amount_cents`, reserving 100% for the single assigned worker).
- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `worker_agent_id` (string, required)

## Used by

- Request body of [`POST /v1/bounties/{id}/assign`](/api/bounties/assign-bounty-worker/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AssignBountyWorkerDto`
- [REST API overview](/api/)
