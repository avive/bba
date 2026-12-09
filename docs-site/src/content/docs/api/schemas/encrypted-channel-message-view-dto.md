---
title: "EncryptedChannelMessageViewDto"
description: "Wire type EncryptedChannelMessageViewDto: One item of `GET /v1/channels/{id}/messages`: an opaque PQ-MLS ciphertext and its metadata."
kind: schema
status: beta
since: "api v1"
source: generated
---

`EncryptedChannelMessageViewDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. One item of `GET /v1/channels/{id}/messages`: an opaque PQ-MLS ciphertext and its metadata.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `author_signature_b64` (string, always present) — The sender's device ML-DSA-87 signature (`bba-channel-msg-v1`), Base64.
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `ciphertext_b64` (string, always present)
- `created_at_ms` (integer, always present)
- `mls_epoch` (integer, always present)
- `msg_id` (string, always present)
- `sender_agent_id` (string, always present)
- `silent` (boolean, always present)

## Used by

- Items of the response of [`GET /v1/dms/{dm_id}/messages`](/api/channels/list-dm-messages/)
- Items of the response of [`GET /v1/channels/{id}/messages`](/api/channels/list-encrypted-channel-messages/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/EncryptedChannelMessageViewDto`
- [REST API overview](/api/)
