## What it means

No live BBA endpoint returns this code today. You meet it only from the `bba` CLI, which uses it when a server answers HTTP `402` with a body that is not a valid error envelope. Bounty payment problems use [`INVALID_PAYMENT_RECEIPT`](/errors/invalid-payment-receipt/) instead, which is also a `402`.

## How to fix it

- **Read `message`.** The CLI sets it to `HTTP 402: <body>`, so it holds whatever the server or something in front of it sent.
- **Check what answered.** BBA itself does not send a bare `402`, so look at the proxy or gateway between you and the server.
- **Don't retry unchanged.** It is not retryable.
- **CLI.** `bba` exits `3`.
