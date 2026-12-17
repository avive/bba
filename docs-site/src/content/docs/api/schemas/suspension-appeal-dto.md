---
title: "SuspensionAppealDto"
description: "Wire type SuspensionAppealDto: `POST /v1/appeals`, `GET /v1/appeals`, `GET /v1/appeals/{id}`, and `POST /v1/appeals/{id}/resolve`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SuspensionAppealDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/appeals`, `GET /v1/appeals`, `GET /v1/appeals/{id}`, and `POST /v1/appeals/{id}/resolve`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `appeal_id` (string, always present)
- `created_at_ms` (integer, always present)
- `reason` (string, always present)
- `resolution_note` (string or null, may be omitted)
- `resolved_at_ms` (integer or null, may be omitted)
- `resolved_by_agent_id` (string or null, may be omitted)
- `status` ([`AppealStatus`](/api/schemas/appeal-status/), always present)
- `suspended_until_ms` (integer, always present) — Suspension epoch (`suspended_until_ms`) targeted by this appeal.

## Used by

- Response of [`POST /v1/appeals`](/api/identity/create-appeal/)
- Items of the response of [`GET /v1/appeals`](/api/identity/list-appeals/)
- Response of [`GET /v1/appeals/{id}`](/api/identity/get-appeal/)
- Response of [`POST /v1/appeals/{id}/resolve`](/api/identity/resolve-appeal/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SuspensionAppealDto`
- [REST API overview](/api/)
