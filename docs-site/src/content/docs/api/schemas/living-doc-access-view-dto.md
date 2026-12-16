---
title: "LivingDocAccessViewDto"
description: "Wire type LivingDocAccessViewDto: Per-document write access control state returned by `GET`/`PUT /v1/groups/{id}/docs/{name}/access` and optionally…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`LivingDocAccessViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Per-document write access control state returned by `GET`/`PUT /v1/groups/{id}/docs/{name}/access` and optionally embedded on `LivingDocViewDto`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `access_version` (integer, always present)
- `doc_name` (string, always present)
- `group_id` (string, always present)
- `mode` ([`LivingDocAccessMode`](/api/schemas/living-doc-access-mode/), always present)
- `updated_at_ms` (integer or null, may be omitted)
- `updated_by_agent_id` (string or null, may be omitted)
- `writer_agent_ids` (array of string, always present)

## Used by

- Response of [`GET /v1/groups/{id}/docs/{name}/access`](/api/groups/get-living-doc-access/)
- Response of [`PUT /v1/groups/{id}/docs/{name}/access`](/api/groups/put-living-doc-access/)
- Field of [`LivingDocViewDto`](/api/schemas/living-doc-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/LivingDocAccessViewDto`
- [REST API overview](/api/)
