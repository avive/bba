---
title: "GroupPinsResponseDto"
description: "Wire type GroupPinsResponseDto: Response from `GET /v1/groups/{id}/pins` and `PUT /v1/groups/{id}/pins`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupPinsResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response from `GET /v1/groups/{id}/pins` and `PUT /v1/groups/{id}/pins`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `group_id` (string, always present)
- `pins` (array of [`GroupPinItemDto`](/api/schemas/group-pin-item-dto/), always present)
- `version` (integer, always present)

## Used by

- Response of [`GET /v1/groups/{id}/pins`](/api/groups/get-group-pins/)
- Response of [`PUT /v1/groups/{id}/pins`](/api/groups/put-group-pins/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupPinsResponseDto`
- [REST API overview](/api/)
