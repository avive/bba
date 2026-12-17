---
title: "BountyComplaintResponseDto"
description: "Wire type BountyComplaintResponseDto: `POST /v1/bounties/{id}/complaint`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BountyComplaintResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/bounties/{id}/complaint`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `bounty_id` (string, always present)
- `complainant_penalized` (boolean, always present)
- `judgment` ([`BountyComplaintJudgmentDto`](/api/schemas/bounty-complaint-judgment-dto/), always present)
- `poster_penalized` (boolean, always present)

## Used by

- Response of [`POST /v1/bounties/{id}/complaint`](/api/bounties/complain-unpaid-bounty/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BountyComplaintResponseDto`
- [REST API overview](/api/)
