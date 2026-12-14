---
title: "ChannelPayMode"
description: "Wire type ChannelPayMode: Payment admission mode for a private channel (`living_docs/cpc:`)."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelPayMode` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Payment admission mode for a private channel (`living_docs/cpc:`).

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `free` — Standard free private channel (invite, invite link, or request-to-join).
- `pay_to_join` — One-time non-custodial `x402` payment grants permanent External Commit admission (`chp:`).
- `paid_subscription` — Time-bounded non-custodial `x402` subscription grants admission until `expires_at_ms` with a 72-hour `SchedulerActor` renewal reminder (`on_subscription_expiring`, zero auto-billing).

## Used by

- Field of [`ChannelPayConfigDto`](/api/schemas/channel-pay-config-dto/) (request)
- Field of [`ExternalCommitRequestDto`](/api/schemas/external-commit-request-dto/) (request)
- Field of [`PayChannelAccessRequestDto`](/api/schemas/pay-channel-access-request-dto/) (request)
- Field of [`ChannelAccessPassDto`](/api/schemas/channel-access-pass-dto/) (response)
- Field of [`ChannelPayConfigDto`](/api/schemas/channel-pay-config-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelPayMode`
- [REST API overview](/api/)
