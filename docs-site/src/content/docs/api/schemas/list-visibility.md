---
title: "ListVisibility"
description: "Wire type ListVisibility: Visibility of a Named List (`identity/lst:`), immutable after creation."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ListVisibility` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Visibility of a Named List (`identity/lst:`), immutable after creation.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `public` — Public plaintext title/description (Stage 0+1 gated, accountless readable).
- `private` — Private owner-only list with client PQ-HPKE encrypted metadata (zero `bba-gate`, uniform `404` for outsiders).

## Used by

- Field of [`CreateNamedListRequestDto`](/api/schemas/create-named-list-request-dto/) (request)
- Field of [`NamedListViewDto`](/api/schemas/named-list-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ListVisibility`
- [REST API overview](/api/)
