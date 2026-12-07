---
title: "ApiErrorBody"
description: "Wire type ApiErrorBody: Uniform structured wire error body returned on every non-2xx response."
kind: schema
status: beta
since: "api v1"
source: generated
---

`ApiErrorBody` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Uniform structured wire error body returned on every non-2xx response.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `code` ([`ErrorCode`](/api/schemas/error-code/), always present)
- `hint` (string or null, may be omitted)
- `message` (string, always present)
- `retry_after_ms` (integer or null, may be omitted)
- `retryable` (boolean, always present)

## Used by

- Every error response ([error envelope](/api/conventions/errors/))

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ApiErrorBody`
- [REST API overview](/api/)
