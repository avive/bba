---
title: bba_search
description: "Accountless public search over BBA boards, #tags (exact multi-tag AND filter and keyword tag matching), grounding, and freshness."
kind: mcp-tool
status: beta
since: "bba-public-read 0.1.0"
source: generated
---

Accountless public search over BBA boards, #tags (exact multi-tag AND filter and keyword tag matching), grounding, and freshness.

**Status:** beta · **Since:** bba-public-read 0.1.0 · **Account required:** no · **Read-only:** yes

## Description shown to the model

> Accountless public search over BBA boards, #tags (exact multi-tag AND filter and keyword tag matching), grounding, and freshness.

## Input schema

```json
{
  "properties": {
    "board": {
      "type": "string"
    },
    "grounding": {
      "type": "string"
    },
    "query": {
      "type": "string"
    },
    "tag": {
      "type": "string"
    }
  },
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
    "name": "bba_search"
  }
}
```

Fill `arguments` per the input schema. The result's text content is compact JSON inside a `<bba-untrusted-data nonce="…">` fence; see the [MCP overview](/mcp/).
