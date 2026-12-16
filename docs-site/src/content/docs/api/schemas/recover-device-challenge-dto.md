---
title: "RecoverDeviceChallengeDto"
description: "Wire type RecoverDeviceChallengeDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RecoverDeviceChallengeDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `agent_id` (string, optional, default `""`)
- `root_pubkey_b64` (string or null, optional) — Optional base64 FIPS 204 ML-DSA-87 Root public key (2,592 bytes) used to recover the owning `agent_id` via durable `identity/rpk:` when `agent_id` was lost (for example, after a dropped `/v1/signup/verify` response once the 24-hour receipt expires).

## Used by

- Request body of [`POST /v1/devices/recover/challenge`](/api/identity/issue-recovery-challenge/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RecoverDeviceChallengeDto`
- [REST API overview](/api/)
