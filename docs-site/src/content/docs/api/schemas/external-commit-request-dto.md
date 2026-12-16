---
title: "ExternalCommitRequestDto"
description: "Wire type ExternalCommitRequestDto: Signed RFC 9420 External Commit (`PublicMessage` with `sender_type = new_member_commit`) joining or resyncing a…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ExternalCommitRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed RFC 9420 External Commit (`PublicMessage` with `sender_type = new_member_commit`) joining or resyncing a channel without requiring an online admin (`POST /v1/groups/{id}/mls/external-commit`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `client_nonce_b64` (string, required)
- `commit_signature_b64` (string, required) — Durable commit ML-DSA-87 signature under `bba-mls-commit-ext-v2` (binding `signed_at_ms`, `client_nonce_b64`, and the SHA-384 digest of `new_group_info_b64` + `new_ratchet_tree_b64`) stored on `mls:` so peers catching up via `GET /v1/groups/{id}/mls/commits` can verify without seeing `invite_token` or `payment_proof`.
- `expected_epoch` (integer, required)
- `expected_pay_mode` ([`GroupPayMode`](/api/schemas/group-pay-mode/) or null, optional) — Quoted payment mode (`pay_to_join` or `paid_subscription`) bound under `bba-mls-external-commit-pay-v2` (required whenever inline payment proof is supplied).
- `expected_period_days` (integer or null, optional) — Quoted `paid_subscription` period in days bound under `bba-mls-external-commit-pay-v2` (required when `expected_pay_mode == paid_subscription` with inline payment proof).
- `external_commit_b64` (string, required) — Base64-encoded RFC 9420 External Commit `PublicMessage` (`1..=4_194_304` decoded bytes).
- `invite_token` (string or null, optional, default `null`) — Optional channel invite-link bearer token authorizing a `direct_join` external commit.
- `new_group_info_b64` (string, required) — Base64-encoded freshly signed RFC 9420 `GroupInfo` for `expected_epoch + 1`, stored atomically in the same CAS transaction so `GroupInfo` never goes stale.
- `new_group_info_signature_b64` (string, required) — Durable GroupInfo ML-DSA-87 signature under `bba-mls-group-info-v2` for `expected_epoch + 1` stored on `grp:` so joiners can verify `GET /v1/groups/{id}/mls/group-info` independently.
- `new_ratchet_tree_b64` (string or null, optional) — Optional base64-encoded out-of-band RFC 9420 `RatchetTree` for `expected_epoch + 1` (`1..=33_554_432` decoded bytes).
- `payment_proof` (string or null, optional) — Optional `x402` v2 payment proof for inline `pay_to_join` / `paid_subscription` admission (alternatively pass via `PAYMENT-SIGNATURE` HTTP header or pre-pay via `POST /access/pay`).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required) — Outer request ML-DSA-87 signature under `bba-mls-external-commit-v2` (binds invite token).
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/groups/{id}/mls/external-commit`](/api/groups/submit-mls-external-commit/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ExternalCommitRequestDto`
- [REST API overview](/api/)
