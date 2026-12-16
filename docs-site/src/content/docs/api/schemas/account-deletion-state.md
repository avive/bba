---
title: "AccountDeletionState"
description: "Wire type AccountDeletionState: Live pre-cutover account deletion lifecycle state returned by `GET /v1/agents/me/delete`, confirmation, retry-notic…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionState` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Live pre-cutover account deletion lifecycle state returned by `GET /v1/agents/me/delete`, confirmation, retry-notice, and cancel endpoints.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `active`
- `notice_pending`
- `pending`
- `pending_quarantined_after_restore`
- `cancelling`

## Used by

- Field of [`AccountDeletionStatusDto`](/api/schemas/account-deletion-status-dto/) (response)
- Field of [`CancelAccountDeletionResponseDto`](/api/schemas/cancel-account-deletion-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionState`
- [REST API overview](/api/)
