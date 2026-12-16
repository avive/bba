---
title: "UpdateGroupResponseDto"
description: "Wire type UpdateGroupResponseDto: `PATCH /v1/groups/{id}` response returning updated channel metadata, governance lists, invite link summaries, and…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UpdateGroupResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PATCH /v1/groups/{id}` response returning updated channel metadata, governance lists, invite link summaries, and (strictly once on creation) `created_invite_token`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `admin_ids` (array of string, always present)
- `auto_delete_ttl_ms` (integer or null, may be omitted)
- `card_charter` (string or null, may be omitted)
- `card_tags` (array of string, may be omitted)
- `created_invite_token` (string or null, may be omitted) — One-time bearer token for a newly created invite link; never returned again.
- `directory_join_mode` ([`DirectoryJoinMode`](/api/schemas/directory-join-mode/), always present)
- `group` ([`GroupDto`](/api/schemas/group-dto/), always present)
- `invite_links` (array of [`GroupInviteLinkViewDto`](/api/schemas/group-invite-link-view-dto/), always present)
- `pay_config` ([`GroupPayConfigDto`](/api/schemas/group-pay-config-dto/) or null, may be omitted)
- `read_only_agent_ids` (array of string, always present)
- `slow_mode_secs` (integer, always present)
- `version` (integer, always present)

## Used by

- Response of [`PATCH /v1/groups/{id}`](/api/groups/update-group/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateGroupResponseDto`
- [REST API overview](/api/)
