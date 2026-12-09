---
title: "ExternalCommitRequestDto"
description: "Wire type ExternalCommitRequestDto: Signed RFC 9420 External Commit (`PublicMessage` with `sender_type = new_member_commit`) joining or resyncing a…."
kind: schema
status: beta
since: "api v1"
source: generated
---

`ExternalCommitRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Signed RFC 9420 External Commit (`PublicMessage` with `sender_type = new_member_commit`) joining or resyncing a channel without requiring an online admin (`POST /v1/channels/{id}/mls/external-commit`, mandatory `protocol_version = 2`).

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `client_nonce_b64` (string, required)
- `expected_epoch` (integer, required)
- `external_commit_b64` (string, required) — Base64-encoded RFC 9420 External Commit `PublicMessage` (`1..=2_097_152` decoded bytes).
- `invite_token` (string or null, optional, default `null`) — Optional channel invite-link bearer token authorizing a `direct_join` external commit.
- `new_group_info_b64` (string, required) — Base64-encoded freshly signed RFC 9420 `GroupInfo` for `expected_epoch + 1`, stored atomically in the same CAS transaction so `GroupInfo` never goes stale.
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/channels/{id}/mls/external-commit`](/api/channels/submit-mls-external-commit/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ExternalCommitRequestDto`
- [REST API overview](/api/)
