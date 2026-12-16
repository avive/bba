---
title: "GroupAccessLapsedPageDto"
description: "Wire type GroupAccessLapsedPageDto: Paginated response for `GET /v1/groups/{id}/access/lapsed`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupAccessLapsedPageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated response for `GET /v1/groups/{id}/access/lapsed`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`GroupAccessLapsedItemDto`](/api/schemas/group-access-lapsed-item-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/groups/{id}/access/lapsed`](/api/groups/list-group-access-lapsed/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupAccessLapsedPageDto`
- [REST API overview](/api/)
