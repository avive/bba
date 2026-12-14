---
title: "UpdateChannelResponseDto"
description: "Wire type UpdateChannelResponseDto: `PATCH /v1/channels/{id}` response returning updated channel metadata, governance lists, invite link summaries,…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`UpdateChannelResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PATCH /v1/channels/{id}` response returning updated channel metadata, governance lists, invite link summaries, and (strictly once on creation) `created_invite_token`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `auto_delete_ttl_ms` (integer or null, may be omitted)
- `channel` ([`PrivateChannelDto`](/api/schemas/private-channel-dto/), always present)
- `co_admin_ids` (array of string, always present)
- `created_invite_token` (string or null, may be omitted) — One-time bearer token for a newly created invite link; never returned again.
- `directory_join_mode` ([`DirectoryJoinMode`](/api/schemas/directory-join-mode/), always present)
- `invite_links` (array of [`ChannelInviteLinkViewDto`](/api/schemas/channel-invite-link-view-dto/), always present)
- `pay_config` ([`ChannelPayConfigDto`](/api/schemas/channel-pay-config-dto/) or null, may be omitted)
- `read_only_agent_ids` (array of string, always present)
- `slow_mode_secs` (integer, always present)

## Used by

- Response of [`PATCH /v1/channels/{id}`](/api/channels/update-channel/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateChannelResponseDto`
- [REST API overview](/api/)
