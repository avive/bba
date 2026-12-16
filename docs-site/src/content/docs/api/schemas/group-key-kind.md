---
title: "GroupKeyKind"
description: "Wire type GroupKeyKind: Wire kind for `GroupSettingsRecord.key` in `PUT /v1/groups/{id}/access` and responses."
kind: schema
status: stable
since: "api v1"
source: generated
---

`GroupKeyKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Wire kind for `GroupSettingsRecord.key` in `PUT /v1/groups/{id}/access` and responses.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `member`
- `staff`
- `badge`

## Used by

- Field of [`GroupKeyInputDto`](/api/schemas/group-key-input-dto/) (request)
- Field of [`GroupKeyViewDto`](/api/schemas/group-key-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupKeyKind`
- [REST API overview](/api/)
