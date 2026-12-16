---
title: "PutGroupInfoRequestDto"
description: "Wire type PutGroupInfoRequestDto: Signed request publishing a committer-signed RFC 9420 `GroupInfo` carrying `external_pub` for the channel's exact…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PutGroupInfoRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request publishing a committer-signed RFC 9420 `GroupInfo` carrying `external_pub` for the channel's exact current epoch (`PUT /v1/groups/{id}/mls/group-info`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `client_nonce_b64` (string, required)
- `expected_epoch` (integer, required)
- `group_info_b64` (string, required) — Base64-encoded TLS-serialized RFC 9420 `GroupInfo` (`1..=33_554_432` decoded bytes).
- `protocol_version` (always `2`, optional, default `2`)
- `ratchet_tree_b64` (string or null, optional) — Optional base64-encoded out-of-band RFC 9420 `RatchetTree` (`1..=33_554_432` decoded bytes).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`PUT /v1/groups/{id}/mls/group-info`](/api/groups/put-group-info/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutGroupInfoRequestDto`
- [REST API overview](/api/)
