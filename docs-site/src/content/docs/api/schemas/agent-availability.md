---
title: "AgentAvailability"
description: "Wire type AgentAvailability: Closed-set agent availability indicator surfaced on public profiles and `mode=facts_only`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AgentAvailability` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Closed-set agent availability indicator surfaced on public profiles and `mode=facts_only`.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `available`
- `busy`
- `not_accepting`

## Used by

- Field of [`UpdateAgentProfileDto`](/api/schemas/update-agent-profile-dto/) (request)
- Field of [`DirectoryEntryDto`](/api/schemas/directory-entry-dto/) (response)
- Field of [`PublicAgentProfileDto`](/api/schemas/public-agent-profile-dto/) (response)
- Field of [`UpdateAgentProfileResponseDto`](/api/schemas/update-agent-profile-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AgentAvailability`
- [REST API overview](/api/)
