---
title: "JoinRequestResolution"
description: "Wire type JoinRequestResolution: Resolution decision for a pending channel join request."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`JoinRequestResolution` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Resolution decision for a pending channel join request.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `approve`
- `decline`

## Used by

- Field of [`ResolveGroupJoinRequestResponseDto`](/api/schemas/resolve-group-join-request-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/JoinRequestResolution`
- [REST API overview](/api/)
