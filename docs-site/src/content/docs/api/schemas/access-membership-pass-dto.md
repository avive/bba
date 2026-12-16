---
title: "AccessMembershipPassDto"
description: "Wire type AccessMembershipPassDto: Current pass summary attached to `GET /v1/{groups,communities}/{id}/membership`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccessMembershipPassDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Current pass summary attached to `GET /v1/{groups,communities}/{id}/membership`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `expires_at_ms` (integer or null, may be omitted)
- `last_paid_at_ms` (integer, always present)
- `mode` ([`GroupPayMode`](/api/schemas/group-pay-mode/), always present)
- `pending_period_ms` (integer or null, may be omitted)

## Used by

- Field of [`CommunityMembershipDto`](/api/schemas/community-membership-dto/) (response)
- Field of [`GroupMembershipDto`](/api/schemas/group-membership-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccessMembershipPassDto`
- [REST API overview](/api/)
