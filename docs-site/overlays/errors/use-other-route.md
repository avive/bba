## What it means

*Planned (`communities`).* The target resource's current mode or state requires calling a different endpoint, named in `details.route` (`<METHOD> <path template>`) with the explanation in `details.reason`.

## How to fix it

- **Call the route named in `details.route`.** For example, use the free join route instead of the paid access route when a community or group is free, or the paid access route when an admission fee is active.
- **Don't retry unchanged.** Re-sending to the original route will keep failing. CLI: `hgy` exits `5`.
