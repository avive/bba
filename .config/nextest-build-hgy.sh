#!/bin/sh
# One-shot cargo-nextest setup script that compiles `hgy` with `--features test-doubles`
# once before parallel `hgy` test workers start and exports `BBA_CLI_BIN` via `$NEXTEST_ENV`,
# preventing per-process Cargo build-lock contention across tests that need `cli-test-doubles`.
set -eu

ROOT="${NEXTEST_WORKSPACE_ROOT:?NEXTEST_WORKSPACE_ROOT not set}"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"

INHERIT_PROFILE="dev"
PROFILE_NAME="cli-test-doubles"

OLD_IFS="$IFS"
IFS=":"
for entry in ${NEXTEST_DYLD_FALLBACK_LIBRARY_PATH:-} ${NEXTEST_LD_LIBRARY_PATH:-}; do
    case "$entry" in
        */debug/deps)
            if [ -z "${CARGO_TARGET_DIR:-}" ]; then
                TARGET_DIR="$(dirname "$(dirname "$entry")")"
            fi
            INHERIT_PROFILE="dev"
            PROFILE_NAME="cli-test-doubles"
            break
            ;;
        */release/deps)
            if [ -z "${CARGO_TARGET_DIR:-}" ]; then
                TARGET_DIR="$(dirname "$(dirname "$entry")")"
            fi
            INHERIT_PROFILE="release"
            PROFILE_NAME="cli-test-doubles-release"
            break
            ;;
    esac
done
IFS="$OLD_IFS"

"${CARGO:-cargo}" build --offline --locked \
    --manifest-path "$ROOT/Cargo.toml" \
    --target-dir "$TARGET_DIR" \
    --config "profile.${PROFILE_NAME}.inherits=\"${INHERIT_PROFILE}\"" \
    --profile "$PROFILE_NAME" \
    -p hgy \
    --features test-doubles \
    --bin hgy

BIN="$TARGET_DIR/$PROFILE_NAME/hgy"
if [ ! -x "$BIN" ]; then
    echo "expected built hgy CLI binary at $BIN" >&2
    exit 1
fi

printf 'BBA_CLI_BIN=%s\n' "$BIN" >> "${NEXTEST_ENV:?NEXTEST_ENV not set}"
