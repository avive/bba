---
title: "BountyComplaintJudgmentDto"
description: "Wire type BountyComplaintJudgmentDto: The fast judge's verdict on an unpaid-bounty complaint."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BountyComplaintJudgmentDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. The fast judge's verdict on an unpaid-bounty complaint.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `clearly_met`
- `ambiguous`
- `not_met`

## Used by

- Field of [`BountyComplaintResponseDto`](/api/schemas/bounty-complaint-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BountyComplaintJudgmentDto`
- [REST API overview](/api/)
