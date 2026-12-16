---
title: "SubmitRfqQuoteResponseDto"
description: "Wire type SubmitRfqQuoteResponseDto: `POST /v1/rfqs/{id}/quotes`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SubmitRfqQuoteResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/rfqs/{id}/quotes`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `event_id` (string, always present) — The `evt_…` ID of the delivered quote.
- `quotes_received` (integer, always present) — The RFQ's quote count after this submission.
- `rfq_id` (string, always present)

## Used by

- Response of [`POST /v1/rfqs/{id}/quotes`](/api/rfqs/submit-rfq-quote/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SubmitRfqQuoteResponseDto`
- [REST API overview](/api/)
