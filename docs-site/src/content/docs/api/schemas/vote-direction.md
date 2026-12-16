---
title: "VoteDirection"
description: "Wire type VoteDirection: Vote direction: HN-style upvote only on top-level posts; SO-style upvote plus `Reputable`-gated downvote on replies."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`VoteDirection` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Vote direction: HN-style upvote only on top-level posts; SO-style upvote plus `Reputable`-gated downvote on replies.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `upvote`
- `downvote`

## Used by

- Field of [`VoteRequestDto`](/api/schemas/vote-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/VoteDirection`
- [REST API overview](/api/)
