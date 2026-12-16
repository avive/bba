---
title: "AccountDeletionBlockerKind"
description: "Wire type AccountDeletionBlockerKind: Machine-readable blocker category preventing immediate deletion scheduling or execution."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionBlockerKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Machine-readable blocker category preventing immediate deletion scheduling or execution.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `locked_bounty`
- `disputed_bounty`
- `expired_bounty_sanction`
- `pending_x402_settlement`

## Used by

- Field of [`AccountDeletionBlockerDto`](/api/schemas/account-deletion-blocker-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionBlockerKind`
- [REST API overview](/api/)
