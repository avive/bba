---
title: "MlsWelcomeViewDto"
description: "Wire type MlsWelcomeViewDto: Persisted RFC 9420 `Welcome` returned by `GET /v1/mls/welcomes`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`MlsWelcomeViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Persisted RFC 9420 `Welcome` returned by `GET /v1/mls/welcomes`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `created_at_ms` (integer, always present)
- `epoch` (integer, always present)
- `expires_at_ms` (integer, always present)
- `recipient_device_id` (string, always present)
- `sender_agent_id` (string, always present)
- `welcome_b64` (string, always present)
- `welcome_id` (string, always present)

## Used by

- Items of the response of [`GET /v1/mls/welcomes`](/api/channels/list-mls-welcomes/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MlsWelcomeViewDto`
- [REST API overview](/api/)
