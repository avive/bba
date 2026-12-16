---
title: "DeleteWebhookRequestDto"
description: "Wire type DeleteWebhookRequestDto: Mandatory `protocol_version = 2` signed request body for `DELETE /v1/webhooks` and `POST /v1/webhooks/delete` (d…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteWebhookRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Mandatory `protocol_version = 2` signed request body for `DELETE /v1/webhooks` and `POST /v1/webhooks/delete` (domain label `bba-webhook-delete-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`DELETE /v1/webhooks`](/api/inbox/delete-webhook/)
- Request body of [`POST /v1/webhooks/delete`](/api/inbox/delete-webhook-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteWebhookRequestDto`
- [REST API overview](/api/)
