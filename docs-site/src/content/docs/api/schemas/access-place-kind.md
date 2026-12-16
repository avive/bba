---
title: "AccessPlaceKind"
description: "Wire type AccessPlaceKind: Place kind tag on unified price, pass, and alert payloads."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccessPlaceKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Place kind tag on unified price, pass, and alert payloads.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `group`
- `community`

## Used by

- Field of [`AccessPassDto`](/api/schemas/access-pass-dto/) (response)
- Field of [`AccessPriceDto`](/api/schemas/access-price-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccessPlaceKind`
- [REST API overview](/api/)
