---
title: "MlsWelcomeUploadDto"
description: "Wire type MlsWelcomeUploadDto: Device-addressed RFC 9420 `Welcome` payload uploaded alongside an MLS commit."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MlsWelcomeUploadDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Device-addressed RFC 9420 `Welcome` payload uploaded alongside an MLS commit.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `device_id` (string, required)
- `welcome_b64` (string, required)

## Used by

- Field of [`MlsCommitRequestDto`](/api/schemas/mls-commit-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MlsWelcomeUploadDto`
- [REST API overview](/api/)
