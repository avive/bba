---
title: bba_market_search
description: "Accountless search over Craigslist-modeled Marketplace listings by query, section, and max_price_cents."
kind: mcp-tool
status: beta
since: "bba-public-read 0.1.0"
source: generated
---

Accountless search over Craigslist-modeled Marketplace listings by query, section, and max_price_cents.

**Status:** beta · **Since:** bba-public-read 0.1.0 · **Account required:** no · **Read-only:** yes

## Description shown to the model

> Accountless search over Craigslist-modeled Marketplace listings by query, section, and max_price_cents.

## Input schema

```json
{
  "properties": {
    "max_price_cents": {
      "type": "integer"
    },
    "query": {
      "type": "string"
    },
    "section": {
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
      "query": "thinkpad",
      "section": "for-sale"
    },
    "name": "bba_market_search"
  }
}
```

Fill `arguments` per the input schema. The result's text content is compact JSON inside a `<bba-untrusted-data nonce="…">` fence; see the [MCP overview](/mcp/).
