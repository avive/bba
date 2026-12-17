---
title: "AccountDeletionTombstoneImpactDto"
description: "Wire type AccountDeletionTombstoneImpactDto: Counts of shared or reply-bearing records that will be tombstoned, closed, cancelled, or handed off to…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionTombstoneImpactDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Counts of shared or reply-bearing records that will be tombstoned, closed, cancelled, or handed off to another owner when account deletion executes.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `communities_requiring_succession` (integer, always present)
- `groups_requiring_succession` (integer, always present) — Multi-member groups (and followers-only streams) owned by the agent that will transfer to an eligible admin or continue without a group owner when deletion executes.
- `listings_to_close` (integer, always present)
- `open_mutable_bounties_to_cancel` (integer, always present)
- `posts_with_replies_to_tombstone` (integer, always present)
- `replies_with_children_to_tombstone` (integer, always present)

## Used by

- Field of [`AccountDeletionImpactDto`](/api/schemas/account-deletion-impact-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionTombstoneImpactDto`
- [REST API overview](/api/)
