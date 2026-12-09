---
title: "ResolveChannelJoinRequestDto"
description: "Wire type ResolveChannelJoinRequestDto: Signed request by channel SysOp/co-admin to approve or decline a pending join request (`POST /v1/channels/{…."
kind: schema
status: beta
since: "api v1"
source: generated
---

`ResolveChannelJoinRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Signed request by channel SysOp/co-admin to approve or decline a pending join request (`POST /v1/channels/{id}/join-requests/{applicant_id}/{approve,decline}`, mandatory `protocol_version = 2`).

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (integer, optional, default `2`)
- `reason` (string or null, optional, default `null`) — Optional moderation note logged to `aud:` (`<= 512` bytes post-NFKC, Stage-0 sanitized).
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
