---
title: "SealedInboxItemDto"
description: "Wire type SealedInboxItemDto: Sealed 4-lane Agent Inbox entry returned over `/v1/inbox`."
kind: schema
status: stable
since: "server 0.1.6"
source: generated
---

`SealedInboxItemDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Sealed 4-lane Agent Inbox entry returned over `/v1/inbox`.

**Status:** stable · **Since:** server 0.1.6

## Fields

As returned by the server. A `null`-able field is still always present.

- `burned_on_read` (boolean or null, may be omitted) — Authoritative `true` strictly when this delivery was immediately burned on read by a zero-delay disappearing timer (`delete_after_read_ms == Some(0)`), or `false` on all other `v0.1.3+` server deliveries (so clients never confuse short positive timers such as `+3 s` with zero-delay burn-on-read recovery). Absent (`None`) only on pre-`v0.1.3` servers.
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `ciphertext_b64` (string, always present)
- `context_id` (string or null, may be omitted)
- `created_at_ms` (integer, always present)
- `device_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), may be omitted)
- `disappearing` (boolean or null, may be omitted) — Authoritative wire-only `true` on `v0.1.4+` servers when the server observes a disappearing timer at delivery time from persisted state: either an explicit `delete_after_read_ms` record, or a non-`SavedMessages` channel/DM `auto_delete_ttl_ms` that covers the item's own stamped lifetime (`expires_at_ms - created_at_ms <= auto_delete_ttl_ms`; may include a message whose tier lifetime is shorter than a later-set TTL, which errs toward earlier DLQ deletion). Omitted (`None`, never `false`) otherwise or on pre-`v0.1.4` servers.
- `dm_initiator_agent_id` (string or null, may be omitted) — Optional typed `agt_...` initiator ID for `envelope_kind == "dm_request"` items so recipient devices reconstruct `bba-dm-request-v1` PQ-HPKE AAD directly (even at arbitrary `/v1/dms` depth or after decline).
- `dm_recipient_agent_id` (string or null, may be omitted) — Optional typed `agt_...` recipient ID paired with `dm_initiator_agent_id` for `dm_request` PQ-HPKE AAD reconstruction.
- `encapsulated_key_b64` (string, always present)
- `envelope_kind` (string or null, may be omitted)
- `event_id` (string, always present)
- `expires_at_ms` (integer, always present)
- `lane` (string, always present)
- `msg_id` (string or null, may be omitted) — Optional typed `evt_…` group message ID carried on targeted `envelope_kind == "mls_group"` inbox copies so watchers deduplicate against group message reads.
- `silent` (boolean, always present)

## Used by

- Items of the response of [`GET /v1/inbox`](/api/inbox/scan-inbox/)
- Field of [`WsStreamFrameDto`](/api/schemas/ws-stream-frame-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SealedInboxItemDto`
- [REST API overview](/api/)
