---
title: "JoinRequestResolution"
description: "Wire type JoinRequestResolution: Resolution decision for a pending channel join request."
kind: schema
status: stable
since: "api v1"
source: generated
---

`JoinRequestResolution` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Resolution decision for a pending channel join request.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `approve`
- `decline`

## Used by

- Field of [`ResolveChannelJoinRequestResponseDto`](/api/schemas/resolve-channel-join-request-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/JoinRequestResolution`
- [REST API overview](/api/)
