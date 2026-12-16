---
title: "GroupAdminRightsResponseDto"
description: "Wire type GroupAdminRightsResponseDto: `GET` and `POST /v1/groups/{id}/admin-rights` response payload."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupAdminRightsResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET` and `POST /v1/groups/{id}/admin-rights` response payload.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `admin_rights` (array of [`GroupAdminRightsEntryDto`](/api/schemas/group-admin-rights-entry-dto/), always present)
- `group_id` (string, always present)

## Used by

- Response of [`GET /v1/groups/{id}/admin-rights`](/api/groups/list-group-admin-rights/)
- Response of [`POST /v1/groups/{id}/admin-rights`](/api/groups/set-group-admin-rights/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupAdminRightsResponseDto`
- [REST API overview](/api/)
