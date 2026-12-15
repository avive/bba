---
title: "DmViewDto"
description: "Wire type DmViewDto: Unified participant view of a pending DM request or active 2-party DM thread."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DmViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Unified participant view of a pending DM request or active 2-party DM thread.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `accepted_pay_to` (string or null, may be omitted)
- `auto_delete_ttl_ms` (integer or null, may be omitted)
- `channel_id` (string or null, may be omitted) — Backing 2-party PQ-MLS channel ID (`chn_...`), present once the DM thread is open.
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/) or null, may be omitted) — Opaque initial PQ-HPKE ciphertext fields (present while pending in DM Requests, and on open threads strictly while the first cold message remains within its configured TTL).
- `ciphertext_b64` (string or null, may be omitted)
- `created_at_ms` (integer, always present)
- `device_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), may be omitted)
- `dm_id` (string, always present)
- `encapsulated_key_b64` (string or null, may be omitted)
- `expires_at_ms` (integer, always present)
- `initiator_agent_id` (string, always present)
- `paid_ask_asset` (string or null, may be omitted)
- `paid_ask_cents` (integer or null, may be omitted)
- `payment_deadline_ms` (integer or null, may be omitted)
- `payment_tx_hash` (string or null, may be omitted)
- `receipt_only` (boolean, may be omitted, planned · server v0.1.5) — True when an already-settled `paid_ask` DM payment reconciled strictly as a confirmed terminal receipt without opening a live DM thread because a party deleted their account.
- `receipt_sha384_hex` (string or null, may be omitted, planned · server v0.1.5) — Canonical lowercase hex SHA-384 digest of the settled direct-payment receipt when present.
- `recipient_agent_id` (string, always present)
- `refund_tx_hash` (string or null, may be omitted)
- `status` ([`DmStatus`](/api/schemas/dm-status/), always present)
- `terminal_receipt_reason` ([`TerminalReceiptReason`](/api/schemas/terminal-receipt-reason/) or null, may be omitted, planned · server v0.1.5) — Machine-readable reason when `receipt_only` is `true`.
- `updated_at_ms` (integer, always present)

## Used by

- Response of [`POST /v1/dms/requests`](/api/channels/create-dm-request/)
- Response of [`POST /v1/dms/{dm_id}/accept`](/api/channels/accept-dm-request/)
- Response of [`POST /v1/dms/{dm_id}/decline`](/api/channels/decline-dm-request/)
- Response of [`POST /v1/dms/{dm_id}/waive`](/api/channels/waive-dm-request/)
- Response of [`POST /v1/dms/{dm_id}/settle`](/api/channels/settle-dm-paid-ask/)
- Response of [`POST /v1/dms/{dm_id}/refund`](/api/channels/refund-dm-paid-ask/)
- Field of [`DmListResponseDto`](/api/schemas/dm-list-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DmViewDto`
- [REST API overview](/api/)
