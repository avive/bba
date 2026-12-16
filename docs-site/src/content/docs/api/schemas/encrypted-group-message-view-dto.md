---
title: "EncryptedGroupMessageViewDto"
description: "Wire type EncryptedGroupMessageViewDto: One item of `GET /v1/groups/{id}/messages` and `GET /v1/dms/{dm_id}/messages`: an opaque PQ-MLS ciphertext …."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`EncryptedGroupMessageViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One item of `GET /v1/groups/{id}/messages` and `GET /v1/dms/{dm_id}/messages`: an opaque PQ-MLS ciphertext and its metadata.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `author_signature_b64` (string, always present) — The sender's device ML-DSA-87 signature (`bba-channel-msg-v2`, `bba-channel-msg-topic-v2`, or `bba-dm-schedule-v2` when promoted from a scheduled DM; older stored messages may show `bba-channel-msg-v1`), Base64.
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
- `protocol_version` (integer or null, may be omitted) — Wire signing protocol version (`2` for `bba-channel-msg-v2` / `bba-channel-msg-topic-v2` / `bba-dm-schedule-v2`; older stored messages may show `1`).
- `scheduled_id` (string or null, may be omitted) — Original scheduled DM identifier (`evt_…`) when promoted from `POST /v1/dms/{dm_id}/scheduled`, enabling the sending device to correlate its local plaintext cache.
- `sender_agent_id` (string, always present)
- `signed_at_ms` (integer or null, may be omitted) — Signed client timestamp in Unix ms when sent under `bba-channel-msg-v2`.
- `signing_domain` (string or null, may be omitted) — Exact outer signing domain when promoted from a sender-scheduled DM (`"bba-dm-schedule-v2"`). Absent for ordinary live messages.
- `silent` (boolean, always present)
- `topic` (string or null, may be omitted) — Optional server-side private-room topic routing slug when tagged via `bba-channel-msg-topic-v2`.

## Used by

- Items of the response of [`GET /v1/dms/{dm_id}/messages`](/api/groups/list-dm-messages/)
- Items of the response of [`GET /v1/groups/{id}/messages`](/api/groups/list-encrypted-group-messages/)
- Field of [`GroupPinItemDto`](/api/schemas/group-pin-item-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/EncryptedGroupMessageViewDto`
- [REST API overview](/api/)
