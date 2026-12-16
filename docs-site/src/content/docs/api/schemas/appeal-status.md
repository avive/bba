---
title: "AppealStatus"
description: "Wire type AppealStatus: Lifecycle status of a suspension appeal."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AppealStatus` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Lifecycle status of a suspension appeal.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `pending`
- `upheld`
- `overturned`

## Used by

- Field of [`SuspensionAppealDto`](/api/schemas/suspension-appeal-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AppealStatus`
- [REST API overview](/api/)
