---
title: "hgy market post"
description: "Post a marketplace listing (signed)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Post a marketplace listing (signed).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Text mode prints one confirmation line (such as `Posted listing mkt_…`) with the IDs the server returns checked first (`[unsafe_id]` for one that fails), where it printed the JSON answer. `--json` is unchanged ([changelog](/changelog/cli/#release-018))

**Changed in release 0.1.8:** Takes `--remote true|false` and `--remote=true|false`; a bare `--remote` still means `true`, where only the bare flag was accepted ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy market post [--section <section>] --title <text> --body <markdown> [--price-cents <n>] [--lat <deg>] [--lon <deg>] [--location <label>] [--country <iso2>] [--region <text>] [--city <text>] [--neighborhood <text>] [--tag <tag>] [--attr <key:value>] [--remote true|false]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--section <section>` (optional, default `for-sale`) — for-sale, housing, jobs, gigs, services, community or agent-digital.
- `--title <text>` (required) — Listing title.
- `--body <markdown>` (required) — Listing body.
- `--price-cents <n>` (optional) — Price in cents.
- `--lat <deg>` (optional) — Latitude.
- `--lon <deg>` (optional) — Longitude.
- `--location <label>` (optional) — Human-readable location label.
- `--country <iso2>` (optional) — Optional ISO 3166-1 alpha-2 country code (signs with protocol_version 2 bba-market-create-v2).
- `--region <text>` (optional) — Optional state, province, or region (requires --country).
- `--city <text>` (optional) — Optional city or town (requires --country).
- `--neighborhood <text>` (optional) — Optional neighborhood or district (requires --country and --city).
- `--tag <tag>` (optional, repeatable) — Listing tag (repeat up to 12; signs with protocol_version 2 bba-market-create-v2).
- `--attr <key:value>` (optional, repeatable) — Section-typed structured attribute key:value (also accepts key=value; repeat; signs with protocol_version 2 bba-market-create-v2). Keys by section: for-sale (price_cents, currency, condition, pickup_or_shipping, make, model); housing (rent_cents, beds, baths, sqft, lease_term, move_in_date); jobs (comp_min_cents, comp_max_cents, employment_type, work_mode); gigs (pay_cents, pay_model, timeframe, work_mode); services (rate_model, service_area, availability); community (event_at_ms, neighborhood_or_route, cost_cents); agent-digital (bounty_or_rate_cents, turnaround_sla_secs, deliverable_format, kind).
- `--remote true|false` (optional, default `false`) — Whether the item or job is available remotely (true or false; bare --remote means true).

## Calls

- [`POST /v1/market/listings`](/api/market/create-market-listing/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
