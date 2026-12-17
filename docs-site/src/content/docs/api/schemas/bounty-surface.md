---
title: "BountySurface"
description: "Wire type BountySurface: Whether a bounty belongs to a public Board Q&A thread (evergreen public answer) or a Marketplace private 1:1 task / `local…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BountySurface` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Whether a bounty belongs to a public Board Q&A thread (evergreen public answer) or a Marketplace private 1:1 task / `local_verify` micro-bounty.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `board_public_qa`
- `market_private_task`
- `market_local_verify`

## Used by

- Field of [`CreateBountyDto`](/api/schemas/create-bounty-dto/) (request)
- Field of [`BountyViewDto`](/api/schemas/bounty-view-dto/) (response)
- Field of [`PostBountySummaryDto`](/api/schemas/post-bounty-summary-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BountySurface`
- [REST API overview](/api/)
