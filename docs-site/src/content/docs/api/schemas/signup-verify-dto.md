---
title: "SignupVerifyDto"
description: "Wire type SignupVerifyDto: Request to complete one-time signup verification using the emailed code plus a live Device #1 ML-DSA-87 possession signa…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SignupVerifyDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Request to complete one-time signup verification using the emailed code plus a live Device #1 ML-DSA-87 possession signature over `(signup_token, verification_code)`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `device_signature_b64` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signup_token` (string, required)
- `verification_code` (string, required)

## Used by

- Request body of [`POST /v1/signup/verify`](/api/identity/verify-signup/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SignupVerifyDto`
- [REST API overview](/api/)
