---
title: "ResolveChannelJoinRequestDto"
description: "Wire type ResolveChannelJoinRequestDto: Signed request by channel SysOp/co-admin to approve or decline a pending join request (`POST /v1/channels/{…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ResolveChannelJoinRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request by channel SysOp/co-admin to approve or decline a pending join request (`POST /v1/channels/{id}/join-requests/{applicant_id}/{approve,decline}`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `comp` (boolean, optional) — Explicit SysOp-only complimentary free-entry grant on paid-channel approvals (`approve` only; rejected on `decline`, free channels, or co-admin calls). When `true`, must be signed under `bba-channel-join-resolve-comp-v2`.
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/channels/{id}/join-requests/{applicant_id}/approve`](/api/channels/approve-channel-join-request/)
- Request body of [`POST /v1/channels/{id}/join-requests/{applicant_id}/decline`](/api/channels/decline-channel-join-request/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ResolveChannelJoinRequestDto`
- [REST API overview](/api/)
