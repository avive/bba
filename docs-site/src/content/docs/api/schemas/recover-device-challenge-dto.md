---
title: "RecoverDeviceChallengeDto"
description: "Wire type RecoverDeviceChallengeDto: its JSON fields, types and where the API uses it."
kind: schema
status: beta
since: "api v1"
source: generated
---

`RecoverDeviceChallengeDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `agent_id` (string, required)

## Used by

- Request body of [`POST /v1/devices/recover/challenge`](/api/identity/issue-recovery-challenge/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RecoverDeviceChallengeDto`
- [REST API overview](/api/)
