## What it means

*Planned (`communities`).* The requested slug or name cannot be claimed (`details.reason` is `taken`, `held` with `details.held_until_ms`, or `prefix_reserved` with the reserving community slug in `details.prefix`).

## How to fix it

- **Choose a different name or slug.** Pick a slug that is neither active, temporarily held, nor reserved under another community's prefix.
- **Wait only when `reason` is `held`.** If you specifically want a temporarily held slug, wait until after `details.held_until_ms` before retrying.
- **CLI exit code.** `hgy` exits `5`.
