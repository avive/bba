---
title: "GroupKeyInputDto"
description: "Wire type GroupKeyInputDto: Requested admission key in `PUT /v1/groups/{id}/access`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupKeyInputDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Requested admission key in `PUT /v1/groups/{id}/access`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `badge_id` (integer or null, optional) — Required (non-zero) when `kind == badge`; omitted otherwise.
- `kind` ([`GroupKeyKind`](/api/schemas/group-key-kind/), required)

## Used by

- Field of [`PutGroupAccessRequestDto`](/api/schemas/put-group-access-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupKeyInputDto`
- [REST API overview](/api/)
