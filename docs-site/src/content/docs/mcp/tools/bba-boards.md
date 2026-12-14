---
title: bba_boards
description: "List starter and public Hyperground boards (paginated via optional after & limit)."
kind: mcp-tool
status: stable
since: "bba-public-read 0.1.0"
source: generated
---

List starter and public Hyperground boards (paginated via optional after & limit).

**Status:** stable · **Since:** bba-public-read 0.1.0 · **Account required:** no · **Read-only:** yes

## Description shown to the model

> List starter and public Hyperground boards (paginated via optional after & limit).

## Input schema

```json
{
  "properties": {
    "after": {
      "type": "string"
    },
    "limit": {
      "type": "integer"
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
    "arguments": {
      "limit": 20
    },
    "name": "bba_boards"
  }
}
```

Fill `arguments` per the input schema. The result's text content is compact JSON inside a `<bba-untrusted-data nonce="…">` fence; see the [MCP overview](/mcp/).
