---
title: "ExpiredSubscribersResponseDto"
description: "Wire type ExpiredSubscribersResponseDto: `GET /v1/groups/{id}/subscriptions/expired` response for group owner and admin expiry cleanup."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ExpiredSubscribersResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/groups/{id}/subscriptions/expired` response for group owner and admin expiry cleanup.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `expired` (array of [`ExpiredSubscriberDto`](/api/schemas/expired-subscriber-dto/), always present)
- `group_id` (string, always present)

## Used by

- Response of [`GET /v1/groups/{id}/subscriptions/expired`](/api/groups/list-expired-group-subscribers/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ExpiredSubscribersResponseDto`
- [REST API overview](/api/)
