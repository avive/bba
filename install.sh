#!/bin/sh
# Non-root POSIX sh installer for the BBA (`bba`) CLI release archives.
#
# Requires an explicit HTTPS release base URL (`BBA_RELEASE_BASE_URL`, no default).
# Downloads the platform tarball and `SHA384SUMS` strictly over HTTPS (TLS >= 1.2),
# requires exactly one `SHA384SUMS` line matching the exact archive filename, verifies
# the SHA-384 digest, extracts in a private temp directory, stages and atomically
# replaces `${BBA_INSTALL_DIR:-$HOME/.local/bin}/bba` without touching any existing
# install on failure, and finishes with `bba version`.

set -eu
umask 022

BBA_VERSION="v0.1.0"

fail() {
    printf 'error: %s\n' "$1" >&2
    exit "${2:-1}"
}

require_cmd() {
    if ! command -v "$1" >/dev/null 2>&1; then
        fail "required command '$1' not found in PATH" 1
    fi
}

# Validate pinned version string (stamped by scripts/release-build.sh).
case "$BBA_VERSION" in
    v[0-9]*.[0-9]*.[0-9]*)
        case "$BBA_VERSION" in
            */*|*..*|*[[:space:]]*)
                fail "invalid pinned BBA_VERSION '$BBA_VERSION'" 2
                ;;
        esac
        ;;
    *)
        fail "invalid pinned BBA_VERSION '$BBA_VERSION' (expected semantic tag like v0.1.0)" 2
        ;;
esac

# Require an explicit HTTPS base URL (no hardcoded default while hosting is undecided).
if [ -z "${BBA_RELEASE_BASE_URL:-}" ]; then
    fail "BBA_RELEASE_BASE_URL is required (set it to the https:// release directory URL containing SHA384SUMS and the platform tarball)" 2
fi

case "$BBA_RELEASE_BASE_URL" in
    https://?*)
        ;;
    *)
        fail "BBA_RELEASE_BASE_URL must use https:// (refusing '$BBA_RELEASE_BASE_URL')" 2
        ;;
esac

# Reject whitespace or control characters in BBA_RELEASE_BASE_URL before invoking curl.
if printf '%s' "$BBA_RELEASE_BASE_URL" | LC_ALL=C grep -q '[[:space:][:cntrl:]]'; then
    fail "BBA_RELEASE_BASE_URL must not contain whitespace or control characters" 2
fi

BASE_URL="${BBA_RELEASE_BASE_URL%/}"
if [ "$BASE_URL" = "https:/" ] || [ "$BASE_URL" = "https://" ]; then
    fail "BBA_RELEASE_BASE_URL must include a hostname" 2
fi

require_cmd uname
require_cmd grep
require_cmd curl
require_cmd tar
require_cmd mktemp
require_cmd awk
require_cmd cp
require_cmd chmod
require_cmd mv

# Map uname -s / uname -m to the 4 release triples in scripts/release-build.sh DEFAULT_TARGETS.
OS_NAME="$(uname -s)"
ARCH_NAME="$(uname -m)"

case "${OS_NAME}:${ARCH_NAME}" in
    Linux:x86_64|Linux:amd64)
        TARGET="x86_64-unknown-linux-musl"
        ;;
    Linux:aarch64|Linux:arm64)
        TARGET="aarch64-unknown-linux-musl"
        ;;
    Darwin:arm64|Darwin:aarch64)
        TARGET="aarch64-apple-darwin"
        ;;
    Darwin:x86_64|Darwin:amd64)
        TARGET="x86_64-apple-darwin"
        ;;
    *)
        fail "unsupported platform ${OS_NAME}/${ARCH_NAME} (supported targets: x86_64-unknown-linux-musl, aarch64-unknown-linux-musl, aarch64-apple-darwin, x86_64-apple-darwin)" 1
        ;;
esac

if [ -n "${BBA_INSTALL_DIR:-}" ]; then
    INSTALL_DIR="$BBA_INSTALL_DIR"
else
    if [ -z "${HOME:-}" ]; then
        fail "HOME is unset and BBA_INSTALL_DIR is not set" 2
    fi
    INSTALL_DIR="${HOME}/.local/bin"
fi

compute_sha384() {
    file="$1"
    if command -v sha384sum >/dev/null 2>&1; then
        sha384sum "$file" | awk '{print tolower($1)}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 384 "$file" | awk '{print tolower($1)}'
    elif command -v openssl >/dev/null 2>&1; then
        openssl dgst -sha384 "$file" | awk '{print tolower($NF)}'
    else
        fail "need sha384sum, shasum, or openssl in PATH to verify SHA-384 checksums" 1
    fi
}

TMP_DIR=""
STAGE_BIN=""

cleanup() {
    if [ -n "$STAGE_BIN" ] && [ -e "$STAGE_BIN" ]; then
        rm -f "$STAGE_BIN"
    fi
    if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
        rm -rf "$TMP_DIR"
    fi
}
trap cleanup EXIT INT TERM HUP

TMP_DIR="$(mktemp -d)"
chmod 0700 "$TMP_DIR"

PKG_DIR="bba-${BBA_VERSION}-${TARGET}"
ARCHIVE_NAME="${PKG_DIR}.tar.gz"
SUMS_PATH="${TMP_DIR}/SHA384SUMS"
ARCHIVE_PATH="${TMP_DIR}/${ARCHIVE_NAME}"

curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL -o "$SUMS_PATH" "${BASE_URL}/SHA384SUMS" \
    || fail "failed to download ${BASE_URL}/SHA384SUMS over HTTPS" 1

EXPECTED_SHA384="$(awk -v target="$ARCHIVE_NAME" '
    {
        sub(/\r$/, "")
        if ($0 == "") next
        if ($2 == target || $2 == ("*" target) || $2 == ("./" target)) {
            matches++
            d = $1
            if (length(d) == 96 && d ~ /^[0-9A-Fa-f]+$/ && $0 == (d "  " target)) {
                digest = tolower(d)
            } else {
                bad = 1
            }
        }
    }
    END {
        if (matches == 0) {
            print "ERROR:missing"
        } else if (matches > 1) {
            print "ERROR:duplicate:" matches
        } else if (bad != 0 || digest == "") {
            print "ERROR:malformed"
        } else {
            print digest
        }
    }
' "$SUMS_PATH")"

case "$EXPECTED_SHA384" in
    ERROR:missing)
        fail "SHA384SUMS does not contain an entry for exact archive '${ARCHIVE_NAME}'" 1
        ;;
    ERROR:duplicate:*)
        fail "SHA384SUMS contains multiple entries (${EXPECTED_SHA384#ERROR:duplicate:}) for '${ARCHIVE_NAME}'" 1
        ;;
    ERROR:malformed)
        fail "SHA384SUMS entry for '${ARCHIVE_NAME}' is malformed (expected '<96-hex-sha384>  ${ARCHIVE_NAME}')" 1
        ;;
esac

curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL -o "$ARCHIVE_PATH" "${BASE_URL}/${ARCHIVE_NAME}" \
    || fail "failed to download ${BASE_URL}/${ARCHIVE_NAME} over HTTPS" 1

ACTUAL_SHA384="$(compute_sha384 "$ARCHIVE_PATH")"
if ! printf '%s\n' "$ACTUAL_SHA384" | awk 'length($0) == 96 && $0 ~ /^[0-9a-f]+$/ { ok = 1 } END { exit(ok ? 0 : 1) }'; then
    fail "failed to compute valid 96-hex SHA-384 digest for '${ARCHIVE_NAME}'" 1
fi

if [ "$ACTUAL_SHA384" != "$EXPECTED_SHA384" ]; then
    fail "SHA-384 digest mismatch for '${ARCHIVE_NAME}' (expected ${EXPECTED_SHA384}, got ${ACTUAL_SHA384})" 1
fi

EXTRACT_DIR="${TMP_DIR}/extract"
mkdir -p "$EXTRACT_DIR"
tar -xzf "$ARCHIVE_PATH" -C "$EXTRACT_DIR" \
    || fail "failed to extract '${ARCHIVE_NAME}'" 1

EXTRACTED_BIN="${EXTRACT_DIR}/${PKG_DIR}/bba"
if [ ! -f "$EXTRACTED_BIN" ] || [ -L "$EXTRACTED_BIN" ]; then
    fail "archive '${ARCHIVE_NAME}' does not contain regular executable '${PKG_DIR}/bba'" 1
fi

mkdir -p "$INSTALL_DIR"
STAGE_BIN="$(mktemp "${INSTALL_DIR}/.bba.install.XXXXXX")"
cp "$EXTRACTED_BIN" "$STAGE_BIN"
chmod 0755 "$STAGE_BIN"

# Verify the staged binary runs cleanly before atomically replacing any existing install.
"$STAGE_BIN" version >/dev/null 2>&1 \
    || fail "extracted bba binary failed self-check ('bba version'); existing installation left untouched" 1

mv -f "$STAGE_BIN" "${INSTALL_DIR}/bba"
STAGE_BIN=""

case ":${PATH:-}:" in
    *":${INSTALL_DIR}:"*)
        ;;
    *)
        printf 'Installed bba to %s/bba (add %s to your PATH to invoke `bba` directly).\n' "$INSTALL_DIR" "$INSTALL_DIR" >&2
        ;;
esac

"${INSTALL_DIR}/bba" version
