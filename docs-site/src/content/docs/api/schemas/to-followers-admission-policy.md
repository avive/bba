---
title: "ToFollowersAdmissionPolicy"
description: "Wire type ToFollowersAdmissionPolicy: Admission policy governing how active followers join an agent's PQ-E2EE `to_followers` stream."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ToFollowersAdmissionPolicy` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Admission policy governing how active followers join an agent's PQ-E2EE `to_followers` stream.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `open` — Any active follower (without bilateral FullBlock or pending eviction) may join offline via RFC 9420 External Commit.
- `approval_required` — Active followers must submit a join request for owner approval and MLS Welcome admission.
- `paid_subscription` — Active followers must also hold a live paid subscription pass on the followers-only stream.

## Used by

- Field of [`ConfigureToFollowersStreamDto`](/api/schemas/configure-to-followers-stream-dto/) (request)
- Field of [`ToFollowersStreamDto`](/api/schemas/to-followers-stream-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ToFollowersAdmissionPolicy`
- [REST API overview](/api/)
