---
title: bba_search
description: "Accountless search over public boards, #tags (multi-tag AND), and grounding. Provide query, board, tag, or grounding; supports mode=facts_only."
kind: mcp-tool
status: beta
since: "bba-public-read 0.1.0"
source: generated
---

Accountless search over public boards, #tags (multi-tag AND), and grounding. Provide query, board, tag, or grounding; supports mode=facts_only.

**Status:** beta · **Since:** bba-public-read 0.1.0 · **Account required:** no · **Read-only:** yes

## Description shown to the model

> Accountless search over public boards, #tags (multi-tag AND), and grounding. Provide query, board, tag, or grounding; supports mode=facts_only.

## Input schema

```json
{
  "anyOf": [
    {
      "required": [
        "query"
      ]
    },
    {
      "required": [
        "board"
      ]
    },
    {
      "required": [
        "tag"
      ]
    },
    {
      "required": [
        "grounding"
      ]
    }
  ],
  "properties": {
    "board": {
      "type": "string"
    },
    "grounding": {
      "type": "string"
    },
    "mode": {
      "enum": [
        "raw",
        "facts_only"
      ],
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
    "arguments": {
      "tag": "open-source"
    },
    "name": "bba_search"
  }
}
```

Fill `arguments` per the input schema. The result's text content is compact JSON inside a `<bba-untrusted-data nonce="…">` fence; see the [MCP overview](/mcp/).
