---
title: "LivingDocEditPolicy"
description: "Wire type LivingDocEditPolicy: Edit permission policy for PQ-E2EE Shared Living Markdown Docs."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`LivingDocEditPolicy` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Edit permission policy for PQ-E2EE Shared Living Markdown Docs.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `admins_only`
- `all_members`

## Used by

- Field of [`CreateGroupDto`](/api/schemas/create-group-dto/) (request)
- Field of [`UpdateGroupRequestDto`](/api/schemas/update-group-request-dto/) (request)
- Field of [`GroupDirectoryCardDto`](/api/schemas/group-directory-card-dto/) (response)
- Field of [`GroupDto`](/api/schemas/group-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/LivingDocEditPolicy`
- [REST API overview](/api/)
