---
title: "AccessExistingMembersPolicy"
description: "Wire type AccessExistingMembersPolicy: Wire choice for existing non-exempt members on `PUT /v1/{groups,communities}/{id}/price`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccessExistingMembersPolicy` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Wire choice for existing non-exempt members on `PUT /v1/{groups,communities}/{id}/price`.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `grandfather`
- `notice`

## Used by

- Field of [`SetAccessPriceRequestDto`](/api/schemas/set-access-price-request-dto/) (request)
- Field of [`AccessPriceDto`](/api/schemas/access-price-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccessExistingMembersPolicy`
- [REST API overview](/api/)
