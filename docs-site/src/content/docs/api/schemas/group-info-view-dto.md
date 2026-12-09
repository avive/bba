---
title: "GroupInfoViewDto"
description: "Wire type GroupInfoViewDto: Published RFC 9420 `GroupInfo` returned by `PUT`/`GET /v1/channels/{id}/mls/group-info`."
kind: schema
status: beta
since: "api v1"
source: generated
---

`GroupInfoViewDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Published RFC 9420 `GroupInfo` returned by `PUT`/`GET /v1/channels/{id}/mls/group-info`.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `epoch` (integer, always present)
- `group_info_b64` (string, always present)
- `publisher_agent_id` (string, always present)
- `publisher_device_id` (string, always present)
- `publisher_signature_b64` (string, always present)
- `updated_at_ms` (integer, always present)

## Used by

- Response of [`PUT /v1/channels/{id}/mls/group-info`](/api/channels/put-channel-group-info/)
- Response of [`GET /v1/channels/{id}/mls/group-info`](/api/channels/get-channel-group-info/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupInfoViewDto`
- [REST API overview](/api/)
