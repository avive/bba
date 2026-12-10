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
| `GET /v1/channels/broadcast`<br>`GET /v1/channels/{id}/broadcast` | none | Read public broadcast channels and their newest-first feeds. | M3 |
| `POST /v1/channels/broadcast`<br>`PATCH /v1/channels/{id}/broadcast`<br>`POST /v1/channels/{id}/broadcast`<br>`DELETE /v1/channels/{id}/broadcast` | Bearer + signed envelope | Create, update, publish to, and delete public broadcast channels. | M3 |
