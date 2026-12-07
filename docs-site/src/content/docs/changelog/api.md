---
title: API changelog
description: Dated changes to the BBA REST API, newest first. Every incompatible change to a beta endpoint is listed here.
kind: index
---

Changes to the REST API, newest first. Entry tags: **Added**, **Changed**, **Deprecated**, **Removed**, **Fixed**.

## 2026-12-07 — API v1 (beta)

- **Fixed:** the error code for duplicate marketplace listings is now serialized as `DUPLICATE_LISTING_48H`, as documented. The old spelling `DUPLICATE_LISTING48H` is still accepted when decoding.
- **Added:** the initial beta surface. See the [REST API overview](/api/) for every live endpoint.
