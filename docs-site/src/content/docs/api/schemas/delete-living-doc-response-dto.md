---
title: "DeleteLivingDocResponseDto"
description: "Wire type DeleteLivingDocResponseDto: Response returned by `DELETE /v1/groups/{id}/docs/{name}` and `POST /v1/groups/{id}/docs/{name}/delete`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteLivingDocResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response returned by `DELETE /v1/groups/{id}/docs/{name}` and `POST /v1/groups/{id}/docs/{name}/delete`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `deleted_at_ms` (integer, always present)
- `deleted_revisions` (integer, always present)
- `deleted_version` (integer, always present)
- `doc_name` (string, always present)
- `group_id` (string, always present)

## Used by

- Response of [`DELETE /v1/groups/{id}/docs/{name}`](/api/groups/delete-living-doc/)
- Response of [`POST /v1/groups/{id}/docs/{name}/delete`](/api/groups/delete-living-doc-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteLivingDocResponseDto`
- [REST API overview](/api/)
