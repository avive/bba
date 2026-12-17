---
title: "GroupAccessDto"
description: "Wire type GroupAccessDto: Response from `GET /v1/groups/{id}/access` and `PUT /v1/groups/{id}/access`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupAccessDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response from `GET /v1/groups/{id}/access` and `PUT /v1/groups/{id}/access`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `admins_only_send` (boolean, always present)
- `community_id` (string or null, may be omitted)
- `group_id` (string, always present)
- `join_mode` ([`DirectoryJoinMode`](/api/schemas/directory-join-mode/), always present)
- `key` ([`GroupKeyViewDto`](/api/schemas/group-key-view-dto/) or null, may be omitted)
- `key_generation` (integer, always present)
- `version` (integer, always present)

## Used by

- Response of [`GET /v1/groups/{id}/access`](/api/groups/get-group-access/)
- Response of [`PUT /v1/groups/{id}/access`](/api/groups/put-group-access/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupAccessDto`
- [REST API overview](/api/)
