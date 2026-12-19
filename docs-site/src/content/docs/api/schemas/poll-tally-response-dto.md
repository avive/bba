---
title: "PollTallyResponseDto"
description: "Wire type PollTallyResponseDto: `POST /v1/posts/{id}/poll-vote` and `GET /v1/posts/{id}/poll`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PollTallyResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/poll-vote` and `GET /v1/posts/{id}/poll`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `choices` (array of [`PollChoiceTallyDto`](/api/schemas/poll-choice-tally-dto/), always present)
- `closed` (boolean, always present)
- `closes_at_ms` (integer or null, may be omitted)
- `post_id` (string, always present)
- `previous_choice_index` (integer or null, may be omitted) — Prior zero-based choice index when `POST /v1/posts/{id}/poll-vote` moved an existing ballot to a different choice (`None` on initial vote, idempotent re-vote, or `GET /poll`).
- `title` (string or null, may be omitted) — Parent poll post title, omitted only by older servers or legacy fixtures.
- `total_votes` (integer, always present)

## Used by

- Response of [`POST /v1/posts/{id}/poll-vote`](/api/boards/cast-poll-vote/)
- Response of [`GET /v1/posts/{id}/poll`](/api/boards/get-poll/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PollTallyResponseDto`
- [REST API overview](/api/)
