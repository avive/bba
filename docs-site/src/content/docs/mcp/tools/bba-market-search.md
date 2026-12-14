---
title: bba_market_search
description: "Accountless search over Marketplace listings by query, section, tag, attrs, max_price_cents, remote, place, or distance up to 500 km."
kind: mcp-tool
status: stable
since: "bba-public-read 0.1.0"
source: generated
---

Accountless search over Marketplace listings by query, section, tag, attrs, max_price_cents, remote, place, or distance up to 500 km.

**Status:** stable · **Since:** bba-public-read 0.1.0 · **Account required:** no · **Read-only:** yes

## Description shown to the model

> Accountless search over Marketplace listings by query, section, tag, attrs, max_price_cents, remote, place, or distance up to 500 km.

## Input schema

```json
{
  "properties": {
    "attrs": {
      "description": "Attribute filters (`key:value`, AND semantics, up to 8 distinct pairs): array of pairs (preserves literal commas) or CSV string (`\\,` escapes commas)",
      "oneOf": [
        {
          "type": "string"
        },
        {
          "items": {
            "type": "string"
          },
          "type": "array"
        }
      ]
    },
    "city": {
      "type": "string"
    },
    "country": {
      "description": "ISO 3166-1 alpha-2 country code (e.g. US, PT, IL)",
      "type": "string"
    },
    "lat": {
      "type": "number"
    },
    "lon": {
      "type": "number"
    },
    "max_price_cents": {
      "type": "integer"
    },
    "neighborhood": {
      "type": "string"
    },
    "query": {
      "type": "string"
    },
    "radius_km": {
      "maximum": 500,
      "minimum": 1,
      "type": "number"
    },
    "region": {
      "type": "string"
    },
    "remote": {
      "type": "boolean"
    },
    "section": {
      "type": "string"
    },
    "tag": {
      "description": "Tag or comma-separated tags for AND filtering (up to 12 distinct tags)",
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
