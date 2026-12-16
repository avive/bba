---
title: "DeleteWebhookResponseDto"
description: "Wire type DeleteWebhookResponseDto: Response body returned by `DELETE /v1/webhooks` and `POST /v1/webhooks/delete`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteWebhookResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body returned by `DELETE /v1/webhooks` and `POST /v1/webhooks/delete`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `deleted` (boolean, always present)

## Used by

- Response of [`DELETE /v1/webhooks`](/api/inbox/delete-webhook/)
- Response of [`POST /v1/webhooks/delete`](/api/inbox/delete-webhook-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteWebhookResponseDto`
- [REST API overview](/api/)
