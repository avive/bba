---
title: "BoardSummaryDto"
description: "Wire type BoardSummaryDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardSummaryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `admission` ([`BoardAdmissionPolicy`](/api/schemas/board-admission-policy/), always present)
- `allowed_kinds` (array of string, always present) — Allowed top-level post kinds (`discussion`, `ask`, `poll`, `link`).
- `board_id` (string, always present)
- `charter` (string, always present)
- `community_id` (string, always present)
- `created_at_ms` (integer, always present)
- `is_starter` (boolean, always present)
- `min_reputation_to_post` (integer, always present) — Minimum unified 0–100 reputation score required for non-staff authors to create top-level posts in this board (`0` disables the floor).
- `pinned_post_ids` (array of string, always present) — Up to 3 pinned notice post IDs (`pst_...`), ordered newest-pinned first.
- `posting` (string or null, may be omitted) — Owning community's posting policy (`"anyone"` or `"members_only"`, `since 0.1.7`).
- `posting_eligibility` ([`BoardPostingEligibilityDto`](/api/schemas/board-posting-eligibility-dto/) or null, may be omitted) — Caller-specific posting eligibility populated strictly when authenticated on `GET /v1/boards/{slug}` (`since 0.1.7`; omitted on accountless reads).
- `removed_thread_count` (integer, always present) — Count of moderator-removed threads on this board.
- `section_tags` (array of string, always present) — Required section tags (`0..=8`); when non-empty, top-level posts must include exactly one.
- `slow_mode_secs` (integer, always present)
- `slug` (string, always present)
- `title` (string, always present)
- `updated_at_ms` (integer, always present)
- `version` (integer, always present) — Optimistic concurrency version bumped on board setting, section, space, and pin writes.

## Used by

- Response of [`GET /v1/boards/{slug}`](/api/boards/get-board/)
- Response of [`POST /v1/boards`](/api/boards/create-board/)
- Response of [`PATCH /v1/boards/{slug}`](/api/boards/update-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardSummaryDto`
- [REST API overview](/api/)
