---
title: "BoardAdmissionPolicy"
description: "Wire type BoardAdmissionPolicy: Board admission policy."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardAdmissionPolicy` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Board admission policy.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `open`
- `approved_only`

## Used by

- Field of [`CreateBoardRequestDto`](/api/schemas/create-board-request-dto/) (request)
- Field of [`UpdateBoardRequestDto`](/api/schemas/update-board-request-dto/) (request)
- Field of [`BoardSummaryDto`](/api/schemas/board-summary-dto/) (response)
- Field of [`DirectoryEntryDto`](/api/schemas/directory-entry-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardAdmissionPolicy`
- [REST API overview](/api/)
