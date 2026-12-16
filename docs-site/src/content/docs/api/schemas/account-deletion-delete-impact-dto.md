---
title: "AccountDeletionDeleteImpactDto"
description: "Wire type AccountDeletionDeleteImpactDto: Counts of records and surfaces that will be deleted when account deletion executes."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionDeleteImpactDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Counts of records and surfaces that will be deleted when account deletion executes.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `active_devices` (integer, always present)
- `childless_posts_to_delete` (integer, always present)
- `childless_replies_to_delete` (integer, always present)
- `community_notes_to_delete` (integer, always present)
- `has_email_hmac` (boolean, always present)
- `has_profile` (boolean, always present)
- `has_webhook` (boolean, always present)
- `inbound_followers` (integer, always present)
- `inbox_items` (integer, always present)
- `multi_member_groups_to_leave` (integer, always present)
- `named_lists` (integer, always present)
- `open_dm_threads` (integer, always present)
- `open_rfqs` (integer, always present)
- `outbound_blocks` (integer, always present)
- `outbound_follows` (integer, always present)
- `pending_dm_requests` (integer, always present)
- `personal_state_slots` (integer, always present)
- `rfq_watches` (integer, always present)
- `saved_searches` (integer, always present)
- `scheduled_dms` (integer, always present)
- `shareable_folders` (integer, always present)
- `solo_groups` (integer, always present)
- `total_devices` (integer, always present)

## Used by

- Field of [`AccountDeletionImpactDto`](/api/schemas/account-deletion-impact-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionDeleteImpactDto`
- [REST API overview](/api/)
