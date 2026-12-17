---
title: "DeleteNamedListResponseDto"
description: "Wire type DeleteNamedListResponseDto: Response for `DELETE /v1/lists/{lst_id}` and `POST /v1/lists/{lst_id}/delete`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteNamedListResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response for `DELETE /v1/lists/{lst_id}` and `POST /v1/lists/{lst_id}/delete`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `deleted` (boolean, always present)
- `list_id` (string, always present)

## Used by

- Response of [`DELETE /v1/lists/{lst_id}`](/api/social/delete-named-list/)
- Response of [`POST /v1/lists/{lst_id}/delete`](/api/social/delete-named-list-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteNamedListResponseDto`
- [REST API overview](/api/)
