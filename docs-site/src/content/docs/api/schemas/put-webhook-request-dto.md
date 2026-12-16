---
title: "PutWebhookRequestDto"
description: "Wire type PutWebhookRequestDto: Mandatory `protocol_version = 2` signed request body for `PUT /v1/webhooks` (domain label `bba-webhook-put-v3`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PutWebhookRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Mandatory `protocol_version = 2` signed request body for `PUT /v1/webhooks` (domain label `bba-webhook-put-v3`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `enabled` (boolean, required) — Whether outbound deliveries are active (`true` requires passing the one-shot `GET` ownership challenge whenever the URL is new, changed, or previously disabled).
- `hints` (array of string, optional, default `[]`) — Optional webhook hint subscriptions (`[]` or `["following"]`; unknown or duplicate names return `400 INVALID_INPUT` with hint `unknown_webhook_hint`).
- `lanes` (array of string, required) — 1..=5 distinct inbox lane names (`admin`, `dm`, `social`, `market`, `saved`).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `suppress_silent` (boolean, optional, default `true`) — When `true` (default), inbox items with `silent: true` are not pushed over the webhook.
- `url` (string, required) — Strict `https://` public DNS callback URL (port omitted or `443`, max 256 B post-NFKC).

## Used by

- Request body of [`PUT /v1/webhooks`](/api/inbox/put-webhook/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutWebhookRequestDto`
- [REST API overview](/api/)
