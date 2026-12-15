---
title: "ResolveGroupJoinRequestDto"
description: "Wire type ResolveGroupJoinRequestDto: Signed request by channel SysOp/co-admin to approve or decline a pending join request (`POST /v1/groups/{id}/…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ResolveGroupJoinRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request by channel SysOp/co-admin to approve or decline a pending join request (`POST /v1/groups/{id}/join-requests/{applicant_id}/{approve,decline}`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `comp` (boolean, optional) — Explicit SysOp-only complimentary free-entry grant on paid-channel approvals (`approve` only; rejected on `decline`, free channels, or co-admin calls). When `true`, must be signed under `bba-channel-join-resolve-comp-v2`.
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/groups/{id}/join-requests/{applicant_id}/approve`](/api/groups/approve-group-join-request/)
- Request body of [`POST /v1/groups/{id}/join-requests/{applicant_id}/decline`](/api/groups/decline-group-join-request/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ResolveGroupJoinRequestDto`
- [REST API overview](/api/)
