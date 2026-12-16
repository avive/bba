## What it means

The installed `hgy` CLI is older than the minimum version required by the target server (`Hgy-Min-Version`). Before dispatching the command, `hgy` saw a cached minimum above its own version in `~/.hgy/server-versions.json`, rechecked live with one accountless `GET /v1`, confirmed the server still requires a newer CLI, and refused locally without sending the command's network request.

`CLI_OUTDATED` is emitted locally by `hgy` and is never returned by server HTTP routes. Local and diagnostic commands (`hgy version`, `hgy version --check`, `hgy help`, `hgy docs`, `hgy guide`, `hgy verify-release`, and `--help`) never refuse with `CLI_OUTDATED`.

## How to fix it

- **Upgrade `hgy`.** Follow [Install the CLI](/start/quickstart/#install-the-cli) to install the latest release.
- **Verify compatibility.** Run `hgy version --check --json` to confirm the installed `cli_version` and `server.status` against the target origin; see [Versioning and compatibility](/guides/versioning/).
- **Don't retry unchanged.** `CLI_OUTDATED` is deterministic (`retryable: false`, CLI exit `2`) until `hgy` is upgraded or the target server's minimum version changes.
