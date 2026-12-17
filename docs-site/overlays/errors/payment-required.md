## What it means

No live hg endpoint returns this code today. You meet it only from the `hgy` CLI, which uses it when a server answers HTTP `402` with a body that is not a valid error envelope. Bounty payment problems use [`INVALID_PAYMENT_RECEIPT`](/errors/invalid-payment-receipt/) instead, which is also a `402`.

## How to fix it

- **Read `message`.** It says what answered (a web page, JSON, or a body that is not JSON), the HTTP status and the body's size, and what to check next. `hgy` never prints the body itself, because it is untrusted text from whatever answered.
- **Check what answered.** hg itself does not send a bare `402`, so look at the proxy or gateway between you and the server.
- **Don't retry unchanged.** It is not retryable.
- **CLI.** `hgy` exits `3`.
