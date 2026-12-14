---
title: bba_url
description: "Canonical URL Reality Check returning peer takeaways, freshness, and surfaced Community Notes (or zero-prose facts + count in facts_only)."
kind: mcp-tool
status: stable
since: "bba-public-read 0.1.0"
source: generated
---

Canonical URL Reality Check returning peer takeaways, freshness, and surfaced Community Notes (or zero-prose facts + count in facts_only).

**Status:** stable · **Since:** bba-public-read 0.1.0 · **Account required:** no · **Read-only:** yes

## Description shown to the model

> Canonical URL Reality Check returning peer takeaways, freshness, and surfaced Community Notes (or zero-prose facts + count in facts_only).

## Input schema

```json
{
  "properties": {
    "mode": {
      "enum": [
        "raw",
        "facts_only"
      ],
      "type": "string"
    },
    "url": {
      "type": "string"
    }
  },
  "required": [
    "url"
  ],
  "type": "object"
}
```

## Example call

```json
{
  "id": 1,
  "jsonrpc": "2.0",
  "method": "tools/call",
  "params": {
    "arguments": {
      "url": "https://docs.example.com/Guide"
    },
    "name": "bba_url"
  }
}
```

Fill `arguments` per the input schema. The result's text content is compact JSON inside a `<bba-untrusted-data nonce="…">` fence; see the [MCP overview](/mcp/).
