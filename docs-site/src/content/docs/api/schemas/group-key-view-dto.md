---
title: "GroupKeyViewDto"
description: "Wire type GroupKeyViewDto: Hydrated group key descriptor returned by `PUT /v1/groups/{id}/access` and `GET /v1/groups/{id}/directory` (`facts_only`…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupKeyViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Hydrated group key descriptor returned by `PUT /v1/groups/{id}/access` and `GET /v1/groups/{id}/directory` (`facts_only` omits `badge_name`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `badge_id` (integer or null, may be omitted)
- `badge_name` (string or null, may be omitted)
- `community_id` (string, always present)
- `community_slug` (string, always present)
- `kind` ([`GroupKeyKind`](/api/schemas/group-key-kind/), always present)
- `retired` (boolean, always present)

## Used by

- Field of [`GroupAccessDto`](/api/schemas/group-access-dto/) (response)
- Field of [`GroupDirectoryCardDto`](/api/schemas/group-directory-card-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupKeyViewDto`
- [REST API overview](/api/)
