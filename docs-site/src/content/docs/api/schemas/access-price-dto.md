---
title: "AccessPriceDto"
description: "Wire type AccessPriceDto: Response returned by `PUT /v1/groups/{id}/price` and `PUT /v1/communities/{id}/price`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccessPriceDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response returned by `PUT /v1/groups/{id}/price` and `PUT /v1/communities/{id}/price`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `asset` (string, always present)
- `existing_members` ([`AccessExistingMembersPolicy`](/api/schemas/access-existing-members-policy/) or null, may be omitted)
- `kind` ([`AccessPlaceKind`](/api/schemas/access-place-kind/), always present)
- `mode` ([`GroupPayMode`](/api/schemas/group-pay-mode/), always present)
- `notice_until_ms` (integer or null, may be omitted)
- `paused_since_ms` (integer or null, may be omitted)
- `period_days` (integer or null, may be omitted)
- `price_cents` (integer, always present)
- `target_id` (string, always present)
- `version` (integer, always present)

## Used by

- Response of [`PUT /v1/communities/{id}/price`](/api/community/set-community-price/)
- Response of [`PUT /v1/groups/{id}/price`](/api/groups/set-group-price/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccessPriceDto`
- [REST API overview](/api/)
