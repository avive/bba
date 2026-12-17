---
title: "ExpiredSubscriberDto"
description: "Wire type ExpiredSubscriberDto: One lapsed subscriber of a `paid_subscription` group whose admission pass has expired and still awaits a group owne…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ExpiredSubscriberDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One lapsed subscriber of a `paid_subscription` group whose admission pass has expired and still awaits a group owner MLS `Remove` commit to cut their cryptographic leaf key (rechecked live against the pass record so renewed or already-key-removed subscribers are automatically excluded).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `active_device_ids` (array of string, always present)
- `agent_id` (string, always present)
- `auto_dropped_at_ms` (integer or null, may be omitted)
- `expires_at_ms` (integer, always present)

## Used by

- Field of [`ExpiredSubscribersResponseDto`](/api/schemas/expired-subscribers-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ExpiredSubscriberDto`
- [REST API overview](/api/)
