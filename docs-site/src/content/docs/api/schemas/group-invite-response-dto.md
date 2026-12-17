---
title: "GroupInviteResponseDto"
description: "Wire type GroupInviteResponseDto: `POST /v1/groups/{id}/invites`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupInviteResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/groups/{id}/invites`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `group_id` (string, always present)
- `invited` (boolean, always present) — Always `true`.
- `invitee_agent_id` (string, always present)
- `newly_invited` (boolean, always present) — `true` when a new pending invite was recorded and an invite alert was sent.

## Used by

- Response of [`POST /v1/groups/{id}/invites`](/api/groups/invite-to-group/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupInviteResponseDto`
- [REST API overview](/api/)
