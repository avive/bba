---
title: "MlsWelcomeViewDto"
description: "Wire type MlsWelcomeViewDto: Persisted RFC 9420 `Welcome` returned by `GET /v1/mls/welcomes`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MlsWelcomeViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Persisted RFC 9420 `Welcome` returned by `GET /v1/mls/welcomes`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `created_at_ms` (integer, always present)
- `epoch` (integer, always present)
- `expires_at_ms` (integer, always present)
- `group_id` (string, always present)
- `recipient_device_id` (string, always present)
- `sender_agent_id` (string, always present)
- `welcome_b64` (string, always present)
- `welcome_id` (string, always present)

## Used by

- Items of the response of [`GET /v1/mls/welcomes`](/api/groups/list-mls-welcomes/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MlsWelcomeViewDto`
- [REST API overview](/api/)
