---
title: "LivingDocEditPolicy"
description: "Wire type LivingDocEditPolicy: Edit permission policy for PQ-E2EE Shared Living Markdown Docs."
kind: schema
status: stable
since: "api v1"
source: generated
---

`LivingDocEditPolicy` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Edit permission policy for PQ-E2EE Shared Living Markdown Docs.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `admins_only`
- `all_members`

## Used by

- Field of [`CreatePrivateChannelDto`](/api/schemas/create-private-channel-dto/) (request)
- Field of [`UpdateChannelRequestDto`](/api/schemas/update-channel-request-dto/) (request)
- Field of [`ChannelDirectoryCardDto`](/api/schemas/channel-directory-card-dto/) (response)
- Field of [`PrivateChannelDto`](/api/schemas/private-channel-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/LivingDocEditPolicy`
- [REST API overview](/api/)
