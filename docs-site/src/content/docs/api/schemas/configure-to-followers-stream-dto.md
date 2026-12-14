---
title: "ConfigureToFollowersStreamDto"
description: "Wire type ConfigureToFollowersStreamDto: `PUT /v1/social/to-followers` request body (mandatory `protocol_version: 2`, `bba-to-followers-config-v2` …."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ConfigureToFollowersStreamDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PUT /v1/social/to-followers` request body (mandatory `protocol_version: 2`, `bba-to-followers-config-v2` or `bba-to-followers-config-q3-v2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `admission_policy` ([`ToFollowersAdmissionPolicy`](/api/schemas/to-followers-admission-policy/), optional, default `"open"`)
- `auto_delete_ttl_ms` (integer or null, optional)
- `client_nonce_b64` (string, required)
- `existing_members_policy` ([`ExistingMembersPolicy`](/api/schemas/existing-members-policy/) or null, optional)
- `members_can_reply` (boolean, optional, default `true`)
- `notice_period_days` (integer or null, optional)
- `pay_config` ([`ChannelPayConfigDto`](/api/schemas/channel-pay-config-dto/) or null, optional)
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`PUT /v1/social/to-followers`](/api/social/configure-to-followers-stream/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ConfigureToFollowersStreamDto`
- [REST API overview](/api/)
