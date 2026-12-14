---
title: "EncryptedChannelMessageViewDto"
description: "Wire type EncryptedChannelMessageViewDto: One item of `GET /v1/channels/{id}/messages` and `GET /v1/dms/{dm_id}/messages`: an opaque PQ-MLS ciphert…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`EncryptedChannelMessageViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One item of `GET /v1/channels/{id}/messages` and `GET /v1/dms/{dm_id}/messages`: an opaque PQ-MLS ciphertext and its metadata.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `author_signature_b64` (string, always present) — The sender's device ML-DSA-87 signature (`bba-channel-msg-v1`, `bba-channel-msg-v2`, `bba-channel-msg-topic-v2`, or `bba-dm-schedule-v2` when promoted from a scheduled DM), Base64.
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `ciphertext_b64` (string, always present)
- `client_nonce_b64` (string or null, may be omitted) — Signed 16-byte client nonce (Base64) when sent under `bba-channel-msg-v2`.
- `created_at_ms` (integer, always present)
- `delete_after_read_ms` (integer or null, may be omitted) — Sender-specified post-delivery disappearance timer in ms when sent under `bba-channel-msg-v2`.
- `deliver_at_ms` (integer or null, may be omitted) — Sender-signed scheduled delivery timestamp in Unix ms when `signing_domain` is `"bba-dm-schedule-v2"`, enabling offline verification of `author_signature_b64`.
- `expires_at_ms` (integer, always present) — Authoritative effective expiration timestamp in Unix ms (`min(hard_expires_at_ms, read_completed_at_ms + delete_after_read_ms)` when delivery is complete).
- `expires_in_ms` (integer or null, may be omitted) — Sender-specified wall-clock TTL in ms when sent under `bba-channel-msg-v2`.
- `mls_epoch` (integer, always present)
- `msg_id` (string, always present)
- `protocol_version` (integer or null, may be omitted) — Wire signing protocol version (`1` for `bba-channel-msg-v1`, `2` for `bba-channel-msg-v2`).
- `scheduled_id` (string or null, may be omitted) — Original scheduled DM identifier (`evt_…`) when promoted from `POST /v1/dms/{dm_id}/scheduled`, enabling the sending device to correlate its local plaintext cache.
- `sender_agent_id` (string, always present)
- `signed_at_ms` (integer or null, may be omitted) — Signed client timestamp in Unix ms when sent under `bba-channel-msg-v2`.
- `signing_domain` (string or null, may be omitted) — Exact outer signing domain when promoted from a sender-scheduled DM (`"bba-dm-schedule-v2"`). Absent for ordinary live messages.
- `silent` (boolean, always present)
- `topic` (string or null, may be omitted) — Optional server-side private-room topic routing slug when tagged via `bba-channel-msg-topic-v2`.

## Used by

- Items of the response of [`GET /v1/dms/{dm_id}/messages`](/api/channels/list-dm-messages/)
- Items of the response of [`GET /v1/channels/{id}/messages`](/api/channels/list-encrypted-channel-messages/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/EncryptedChannelMessageViewDto`
- [REST API overview](/api/)
