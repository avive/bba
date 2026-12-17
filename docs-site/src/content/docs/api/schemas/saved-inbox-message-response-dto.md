---
title: "SavedInboxMessageResponseDto"
description: "Wire type SavedInboxMessageResponseDto: `POST /v1/inbox/saved` confirmation response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SavedInboxMessageResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/inbox/saved` confirmation response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `client_saved_id` (string, always present)
- `created_at_ms` (integer, always present)
- `event_id` (string, always present)
- `expires_at_ms` (integer, always present)
- `lane` (string, always present)

## Used by

- Response of [`POST /v1/inbox/saved`](/api/inbox/save-inbox-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SavedInboxMessageResponseDto`
- [REST API overview](/api/)
