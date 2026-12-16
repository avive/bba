---
title: "GroupAdminRightsEntryDto"
description: "Wire type GroupAdminRightsEntryDto: One admin's rights entry in `GET` / `POST /v1/groups/{id}/admin-rights`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupAdminRightsEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One admin's rights entry in `GET` / `POST /v1/groups/{id}/admin-rights`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `rights` (array of string, always present)

## Used by

- Field of [`GroupAdminRightsResponseDto`](/api/schemas/group-admin-rights-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupAdminRightsEntryDto`
- [REST API overview](/api/)
