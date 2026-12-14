---
title: "ChannelMemberKeysPageDto"
description: "Wire type ChannelMemberKeysPageDto: Paginated channel-scoped device signing key batch returned by `GET /v1/channels/{id}/mls/member-keys` so joinin…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelMemberKeysPageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated channel-scoped device signing key batch returned by `GET /v1/channels/{id}/mls/member-keys` so joining or resyncing a large channel (up to 2,000 device leaves) can verify every MLS ratchet-tree leaf in `<= 10` requests without exhausting per-agent `/v1/agents/{id}/keys` rate limits.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `keys` (array of [`ChannelMemberKeyEntryDto`](/api/schemas/channel-member-key-entry-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/channels/{id}/mls/member-keys`](/api/channels/list-channel-member-keys/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelMemberKeysPageDto`
- [REST API overview](/api/)
