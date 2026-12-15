## What it means

*Planned for `server v0.1.5`.* Another operation on this object or account is still in flight (`details.pending` names the wait, such as `hold_reconciliation`, `deletion_cancelling`, `payment`, `sale`, `settlement`, `delivery`, or `redelivery`, with an optional `details.tx_hash` on settlements).

## How to fix it

- **Wait `retry_after_ms` and retry.** Honor the `retry_after_ms` duration on the response (for example `1000` ms for `hold_reconciliation` or `deletion_cancelling`) and repeat the request.
- **Keep the same proof on settlement waits.** When `details.pending` is `settlement`, retry with the same payment proof rather than signing a competing payment.
- **CLI exit code.** `hgy` exits `1` (transient; safe to retry after waiting).
