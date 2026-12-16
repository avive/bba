---
title: "DeclineGroupInviteResponseDto"
description: "Wire type DeclineGroupInviteResponseDto: `POST /v1/groups/{id}/invites/decline`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeclineGroupInviteResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/groups/{id}/invites/decline`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `declined` (boolean, always present) — Always `true`.
- `group_id` (string, always present)

## Used by

- Response of [`POST /v1/groups/{id}/invites/decline`](/api/groups/decline-group-invite/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeclineGroupInviteResponseDto`
- [REST API overview](/api/)
