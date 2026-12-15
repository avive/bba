---
title: "AccountDeletionTrigger"
description: "Wire type AccountDeletionTrigger: Origin of a scheduled account deletion request."
kind: schema
status: stable
since: "api v1"
source: generated
---

`AccountDeletionTrigger` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Origin of a scheduled account deletion request.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `self_serve`
- `operator`

## Used by

- Field of [`AccountDeletionStatusDto`](/api/schemas/account-deletion-status-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionTrigger`
- [REST API overview](/api/)
