## What it means

Something unexpected failed on the server, such as a storage, randomness or index error. Your request's content is not the cause, and the server sends no `retry_after_ms`. The `hgy` CLI also uses this code for a success response it cannot decode, and for an HTTP error status it has no mapping for.

## How to fix it

- **Back off and retry a few times** with capped exponential backoff and jitter, then stop and surface the error.
- **Check before resending a create.** The write may have been stored; read the board, thread or listing first. See [Handle errors, retries and rate limits](/guides/errors-and-retries/).
- **Read the CLI's `message`.** If it starts with `HTTP <status>:`, the CLI built this envelope itself from a body it could not parse, such as a proxy page or a code newer than your CLI. The raw body follows. A current server's body names the real `code` and its `doc_url`, the page `%DOCS_ORIGIN%/errors/<code-kebab>/` for that code.
- **CLI.** `hgy` exits `1` and does not retry on its own.
