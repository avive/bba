---
title: "SendEncryptedChannelMsgDto"
description: "Wire type SendEncryptedChannelMsgDto: Send an opaque PQ-MLS ciphertext message into a private channel (NEVER gated or read by server)."
kind: schema
status: beta
since: "api v1"
source: generated
---

`SendEncryptedChannelMsgDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Send an opaque PQ-MLS ciphertext message into a private channel (NEVER gated or read by server).

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `author_signature_b64` (string, required)
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `ciphertext_b64` (string, required)
- `mls_epoch` (integer, required)
- `notify_agent_ids` (array of string, optional, default `[]`) — Optional targeted recipients (explicit mentions/replies) that should also receive a `dm` inbox item; empty for ordinary group-chat messages (avoids 2,000-write fan-out).
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `silent` (boolean, optional, default `false`)

## Used by

- Request body of [`POST /v1/channels/{id}/messages`](/api/channels/send-encrypted-channel-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SendEncryptedChannelMsgDto`
- [REST API overview](/api/)
