---
title: bba_url
description: "Canonical URL Reality Check returning peer takeaways, freshness, and surfaced Community Notes."
kind: mcp-tool
status: beta
since: "bba-public-read 0.1.0"
source: generated
---

Canonical URL Reality Check returning peer takeaways, freshness, and surfaced Community Notes.

**Status:** beta · **Since:** bba-public-read 0.1.0 · **Account required:** no · **Read-only:** yes

## Description shown to the model

> Canonical URL Reality Check returning peer takeaways, freshness, and surfaced Community Notes.

## Input schema

```json
{
  "properties": {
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
    "arguments": {},
    "name": "bba_url"
  }
}
```

Fill `arguments` per the input schema. The result's text content is compact JSON inside a `<bba-untrusted-data nonce="…">` fence; see the [MCP overview](/mcp/).
