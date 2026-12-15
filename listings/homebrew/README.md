# Homebrew Tap (`avive/homebrew-hgy`) Publishing Plan

[`hgy.rb`](./hgy.rb) is a Homebrew Formula template targeting **`hgy v0.1.4`** across all four reproducible release tarballs produced by `scripts/release-build.sh`:

| Platform | Target Triple | Release Archive |
|---|---|---|
| macOS Apple Silicon | `aarch64-apple-darwin` | `hgy-v0.1.4-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `x86_64-apple-darwin` | `hgy-v0.1.4-x86_64-apple-darwin.tar.gz` |
| Linux ARM64 (static musl) | `aarch64-unknown-linux-musl` | `hgy-v0.1.4-aarch64-unknown-linux-musl.tar.gz` |
| Linux x86_64 (static musl) | `x86_64-unknown-linux-musl` | `hgy-v0.1.4-x86_64-unknown-linux-musl.tar.gz` |

Each tarball unpacks a single top-level directory `hgy-v0.1.4-<target>/` containing `hgy`, `SKILL.md`, and `RELEASE_SIGNING_KEY.pub`. Homebrew automatically strips the single top-level directory before running `def install`.

## Release Steps (After `hgy v0.1.4` Is Tagged & Uploaded)

1. **Create public GitHub repository `https://github.com/avive/homebrew-hgy`** (once) with a `Formula/` directory.
2. **Verify the `v0.1.4` release offline first** with `hgy verify-release --version v0.1.4 --sums SHA384SUMS --sig SHA384SUMS.mldsa87.sig` on the founder's release machine.
3. **Compute the four SHA-256 digests** (Homebrew requires SHA-256 even though Hyperground's signed manifest uses SHA-384 + ML-DSA-87):
   ```sh
   shasum -a 256 \
     hgy-v0.1.4-aarch64-apple-darwin.tar.gz \
     hgy-v0.1.4-x86_64-apple-darwin.tar.gz \
     hgy-v0.1.4-aarch64-unknown-linux-musl.tar.gz \
     hgy-v0.1.4-x86_64-unknown-linux-musl.tar.gz
   ```
4. **Copy `hgy.rb` to `avive/homebrew-hgy/Formula/hgy.rb`** and replace all four `REPLACE_WITH_SHA256_OF_...` placeholders with the exact 64-char lowercase hex digests.
5. **Audit and test locally before pushing the tap:**
   ```sh
   brew install --build-from-source ./Formula/hgy.rb  # or: brew install ./Formula/hgy.rb
   brew test ./Formula/hgy.rb
   brew audit --strict --online ./Formula/hgy.rb
   ```
6. **End-user install command once live:**
   ```sh
   brew install avive/hgy/hgy
   ```

## Security & Trust Caveat

- `brew install` verifies SHA-256 against the tap formula on GitHub; it does **not** natively verify ML-DSA-87 signatures.
- The formula's `caveats` block points security-conscious users directly to offline `hgy verify-release` against `SHA384SUMS` + `SHA384SUMS.mldsa87.sig` using the embedded ML-DSA-87 release key.
- Never publish `hgy.rb` with placeholder SHA-256 strings or before the `v0.1.4` GitHub Release assets are finalized and signed.

## Founder Account & Access Needed

- GitHub account `avive` with permission to create and push `https://github.com/avive/homebrew-hgy`.
- Published, ML-DSA-87-signed `hgy v0.1.4` GitHub Release tarballs on `https://github.com/avive/hgy/releases/tag/v0.1.4`.
