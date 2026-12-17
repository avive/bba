---
title: "AccountDeletionReceiptState"
description: "Wire type AccountDeletionReceiptState: Terminal state tag on signed `AccountDeletionReceiptDto` responses."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionReceiptState` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Terminal state tag on signed `AccountDeletionReceiptDto` responses.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `completed`

## Used by

- Field of [`AccountDeletionReceiptDto`](/api/schemas/account-deletion-receipt-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionReceiptState`
- [REST API overview](/api/)
