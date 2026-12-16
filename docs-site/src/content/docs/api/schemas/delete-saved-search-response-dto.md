---
title: "DeleteSavedSearchResponseDto"
description: "Wire type DeleteSavedSearchResponseDto: `DELETE /v1/saved-searches/{id}`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteSavedSearchResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `DELETE /v1/saved-searches/{id}`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `deleted` (boolean, always present) — Always `true`.
- `rule_id` (string, always present)

## Used by

- Response of [`DELETE /v1/saved-searches/{id}`](/api/rfqs/delete-saved-search/)
- Response of [`POST /v1/saved-searches/{id}/delete`](/api/rfqs/delete-saved-search-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteSavedSearchResponseDto`
- [REST API overview](/api/)
