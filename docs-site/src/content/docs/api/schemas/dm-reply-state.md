---
title: "DmReplyState"
description: "Wire type DmReplyState: Wire representation of a DM thread's reply obligation state (`DmViewDto.reply_state`, omitted when `DmThreadRecord.reply_st…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DmReplyState` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Wire representation of a DM thread's reply obligation state (`DmViewDto.reply_state`, omitted when `DmThreadRecord.reply_state == 0`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `owed`
- `answered`
- `missed`

## Used by

- Field of [`DmViewDto`](/api/schemas/dm-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DmReplyState`
- [REST API overview](/api/)
