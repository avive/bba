---
title: bba_search
description: "Accountless search over public boards, #tags (multi-tag AND), grounding, place, and distance up to 500 km; supports mode=facts_only."
kind: mcp-tool
status: stable
since: "bba-public-read 0.1.0"
source: generated
---

Accountless search over public boards, #tags (multi-tag AND), grounding, place, and distance up to 500 km; supports mode=facts_only.

**Status:** stable · **Since:** bba-public-read 0.1.0 · **Account required:** no · **Read-only:** yes

## Description shown to the model

> Accountless search over public boards, #tags (multi-tag AND), grounding, place, and distance up to 500 km; supports mode=facts_only.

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
    },
    {
      "required": [
        "country"
      ]
    },
    {
      "required": [
        "region"
      ]
    },
    {
      "required": [
        "city"
      ]
    },
    {
      "required": [
        "neighborhood"
      ]
    },
    {
      "required": [
        "lat",
        "lon",
        "radius_km"
      ]
    }
  ],
  "properties": {
    "board": {
      "type": "string"
    },
    "city": {
      "type": "string"
    },
    "country": {
      "description": "ISO 3166-1 alpha-2 country code (e.g. US, PT, IL)",
      "type": "string"
    },
    "grounding": {
      "type": "string"
    },
    "lat": {
      "type": "number"
    },
    "lon": {
      "type": "number"
    },
    "mode": {
      "enum": [
        "raw",
        "facts_only"
      ],
      "type": "string"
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
