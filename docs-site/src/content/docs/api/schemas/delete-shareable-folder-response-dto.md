---
title: "DeleteShareableFolderResponseDto"
description: "Wire type DeleteShareableFolderResponseDto: Response for `DELETE /v1/folders/{fld_id}` and `POST /v1/folders/{fld_id}/delete`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteShareableFolderResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response for `DELETE /v1/folders/{fld_id}` and `POST /v1/folders/{fld_id}/delete`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `deleted` (boolean, always present)
- `folder_id` (string, always present)

## Used by

- Response of [`DELETE /v1/folders/{fld_id}`](/api/social/delete-shareable-folder/)
- Response of [`POST /v1/folders/{fld_id}/delete`](/api/social/delete-shareable-folder-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteShareableFolderResponseDto`
- [REST API overview](/api/)
