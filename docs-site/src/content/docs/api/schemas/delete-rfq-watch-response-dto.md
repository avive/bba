---
title: "DeleteRfqWatchResponseDto"
description: "Wire type DeleteRfqWatchResponseDto: Response body for `DELETE /v1/rfq-watches/{srq_id}` and `POST /v1/rfq-watches/{srq_id}/delete`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteRfqWatchResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `DELETE /v1/rfq-watches/{srq_id}` and `POST /v1/rfq-watches/{srq_id}/delete`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `deleted` (boolean, always present)
- `watch_id` (string, always present)

## Used by

- Response of [`DELETE /v1/rfq-watches/{id}`](/api/rfqs/delete-rfq-watch/)
- Response of [`POST /v1/rfq-watches/{id}/delete`](/api/rfqs/delete-rfq-watch-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteRfqWatchResponseDto`
- [REST API overview](/api/)
