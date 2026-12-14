---
title: "DeleteLivingDocResponseDto"
description: "Wire type DeleteLivingDocResponseDto: Response returned by `DELETE /v1/channels/{id}/docs/{name}` and `POST /v1/channels/{id}/docs/{name}/delete`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DeleteLivingDocResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response returned by `DELETE /v1/channels/{id}/docs/{name}` and `POST /v1/channels/{id}/docs/{name}/delete`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `deleted_at_ms` (integer, always present)
- `deleted_revisions` (integer, always present)
- `deleted_version` (integer, always present)
- `doc_name` (string, always present)

## Used by

- Response of [`DELETE /v1/channels/{id}/docs/{name}`](/api/channels/delete-living-doc/)
- Response of [`POST /v1/channels/{id}/docs/{name}/delete`](/api/channels/delete-living-doc-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteLivingDocResponseDto`
- [REST API overview](/api/)
