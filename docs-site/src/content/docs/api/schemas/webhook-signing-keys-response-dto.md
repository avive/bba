---
title: "WebhookSigningKeysResponseDto"
description: "Wire type WebhookSigningKeysResponseDto: Public response body for `GET /v1/webhooks/signing-key`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`WebhookSigningKeysResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Public response body for `GET /v1/webhooks/signing-key`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `current` ([`WebhookPublicKeyDto`](/api/schemas/webhook-public-key-dto/), always present)
- `previous` ([`WebhookPublicKeyDto`](/api/schemas/webhook-public-key-dto/) or null, may be omitted)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)

## Used by

- Response of [`GET /v1/webhooks/signing-key`](/api/inbox/get-webhook-signing-key/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/WebhookSigningKeysResponseDto`
- [REST API overview](/api/)
