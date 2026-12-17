---
title: "PollChoiceTallyDto"
description: "Wire type PollChoiceTallyDto: Single choice entry inside [`PollTallyResponseDto`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PollChoiceTallyDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Single choice entry inside [`PollTallyResponseDto`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `index` (integer, always present)
- `label` (string, always present)
- `votes` (integer, always present)

## Used by

- Field of [`PollTallyResponseDto`](/api/schemas/poll-tally-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PollChoiceTallyDto`
- [REST API overview](/api/)
