---
title: "AccountDeletionBlockerDto"
description: "Wire type AccountDeletionBlockerDto: Single active blocker entry returned inside `AccountDeletionStatusDto.blocking_reasons`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionBlockerDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Single active blocker entry returned inside `AccountDeletionStatusDto.blocking_reasons`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `entity_id` (string, always present)
- `kind` ([`AccountDeletionBlockerKind`](/api/schemas/account-deletion-blocker-kind/), always present)
- `retryable` (boolean, always present)

## Used by

- Field of [`AccountDeletionStatusDto`](/api/schemas/account-deletion-status-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionBlockerDto`
- [REST API overview](/api/)
