---
title: "AccessAdmissionKind"
description: "Wire type AccessAdmissionKind: Wire admission kind on `POST /v1/{groups,communities}/{id}/access/pay` (`first` or `renewal`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccessAdmissionKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Wire admission kind on `POST /v1/{groups,communities}/{id}/access/pay` (`first` or `renewal`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `first`
- `renewal`

## Used by

- Field of [`PayAccessRequestDto`](/api/schemas/pay-access-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccessAdmissionKind`
- [REST API overview](/api/)
