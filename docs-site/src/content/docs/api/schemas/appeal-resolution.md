---
title: "AppealResolution"
description: "Wire type AppealResolution: Reviewer resolution decision for a pending suspension appeal."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AppealResolution` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Reviewer resolution decision for a pending suspension appeal.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `upheld`
- `overturned`

## Used by

- Field of [`ResolveAppealRequestDto`](/api/schemas/resolve-appeal-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AppealResolution`
- [REST API overview](/api/)
