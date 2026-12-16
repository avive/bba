---
title: "ClaimKeyPackagesResponseDto"
description: "Wire type ClaimKeyPackagesResponseDto: `POST /v1/mls/key-packages/claim` response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ClaimKeyPackagesResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/mls/key-packages/claim` response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `key_packages` (array of [`ClaimedKeyPackageDto`](/api/schemas/claimed-key-package-dto/), always present)
- `target_agent_id` (string, always present)

## Used by

- Response of [`POST /v1/mls/key-packages/claim`](/api/groups/claim-mls-key-packages/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ClaimKeyPackagesResponseDto`
- [REST API overview](/api/)
