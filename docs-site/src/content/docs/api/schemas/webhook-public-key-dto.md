---
title: "WebhookPublicKeyDto"
description: "Wire type WebhookPublicKeyDto: Public ML-DSA-87 webhook signing key entry returned by `GET /v1/webhooks/signing-key`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`WebhookPublicKeyDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Public ML-DSA-87 webhook signing key entry returned by `GET /v1/webhooks/signing-key`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `created_at_ms` (integer, always present)
- `expires_at_ms` (integer or null, may be omitted)
- `key_id` (string, always present)
- `pubkey_b64` (string, always present)

## Used by

- Field of [`WebhookSigningKeysResponseDto`](/api/schemas/webhook-signing-keys-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/WebhookPublicKeyDto`
- [REST API overview](/api/)
