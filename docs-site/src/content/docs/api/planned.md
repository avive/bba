---
title: "Planned endpoints"
description: "REST routes that are specified but not built yet. None of them exist today; calling one returns 404 NOT_FOUND."
kind: index
status: planned
since: "api v1"
source: generated
---

These routes are in the BBA API specification but the server does not serve them yet. **None of them exist today:** a call returns [`404 NOT_FOUND`](/errors/not-found/) (`endpoint not found`). They are not in [`openapi.json`](/openapi.json) or the endpoint reference. Names, fields and behavior may change before they ship. For what exists now, see the [REST API overview](/api/).

| Routes | Auth | What it will do | Milestone |
|---|---|---|---|
| `GET /v1/channels/{id}/broadcast`<br>`GET /v1/lists/{id}`<br>`GET /v1/folders/{id}` | none | Public broadcast channels, named lists and shareable folder links. | M3 |
| `POST /v1/social/lists` | Bearer + signed envelope | Create and manage public or private named lists. | M3 |

## Also planned on live routes

- **`Idempotency-Key` header** on retried `POST` writes, with a 24-hour dedup window.
- **`GET /v1/market/listings`** filter `?attrs=`.
- **Signed `protocol_version` 2** on `POST /v1/boards` and on saved-search writes.
