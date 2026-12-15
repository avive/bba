#!/bin/sh
# Non-root POSIX sh installer for the Hyperground (`hgy`) CLI release archives.
#
# Requires an explicit HTTPS release base URL (`HGY_RELEASE_BASE_URL`, no default).
# Downloads the platform tarball and `SHA384SUMS` strictly over HTTPS (TLS >= 1.2)
# with bounded connect, low-speed, and total transfer timeouts, requires exactly one
# `SHA384SUMS` line matching the exact archive filename, verifies the SHA-384 digest,
# extracts in a private temp directory, stages and verifies `hgy version --json`
# matches the pinned `HGY_VERSION` before atomically replacing
# `${HGY_INSTALL_DIR:-$HOME/.local/bin}/hgy` without touching any existing install on
# failure, and finishes with `hgy version`.

set -eu
umask 022

HGY_VERSION="v0.1.4"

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
case "$HGY_VERSION" in
    v[0-9]*.[0-9]*.[0-9]*)
        case "$HGY_VERSION" in
            */*|*..*|*[[:space:]]*)
                fail "invalid pinned HGY_VERSION '$HGY_VERSION'" 2
                ;;
        esac
        ;;
    *)
        fail "invalid pinned HGY_VERSION '$HGY_VERSION' (expected semantic tag like v0.1.0)" 2
        ;;
esac

# Require an explicit HTTPS base URL (no hardcoded default while hosting is undecided).
if [ -z "${HGY_RELEASE_BASE_URL:-}" ]; then
    fail "HGY_RELEASE_BASE_URL is required (set it to the https:// release directory URL containing SHA384SUMS and the platform tarball)" 2
fi

case "$HGY_RELEASE_BASE_URL" in
    https://?*)
        ;;
    *)
        fail "HGY_RELEASE_BASE_URL must use https:// (refusing '$HGY_RELEASE_BASE_URL')" 2
        ;;
esac

# Reject whitespace or control characters in HGY_RELEASE_BASE_URL before invoking curl.
if printf '%s' "$HGY_RELEASE_BASE_URL" | LC_ALL=C grep -q '[[:space:][:cntrl:]]'; then
    fail "HGY_RELEASE_BASE_URL must not contain whitespace or control characters" 2
fi

BASE_URL="${HGY_RELEASE_BASE_URL%/}"
if [ "$BASE_URL" = "https:/" ] || [ "$BASE_URL" = "https://" ]; then
    fail "HGY_RELEASE_BASE_URL must include a hostname" 2
fi

require_cmd uname
require_cmd grep
require_cmd curl
require_cmd tar
require_cmd mktemp
require_cmd awk
require_cmd wc
require_cmd cp
require_cmd chmod
require_cmd mv
require_cmd ls
require_cmd id
require_cmd dirname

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

if [ -n "${HGY_INSTALL_DIR:-}" ]; then
    INSTALL_DIR="$HGY_INSTALL_DIR"
else
    if [ -z "${HOME:-}" ]; then
        fail "HOME is unset and HGY_INSTALL_DIR is not set" 2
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

check_dir_private_owner() {
    dir="$1"
    label="$2"
    real_dir="$(cd "$dir" 2>/dev/null && pwd -P)" \
        || fail "cannot access ${label} '${dir}'" 1
    my_uid="$(id -u)"
    dir_status="$(LC_ALL=C ls -ldn "$real_dir" | awk -v uid="$my_uid" '
        NR == 1 {
            mode = $1
            owner = $3
            if (substr(mode, 1, 1) != "d") { print "notdir"; exit }
            if (owner != uid) { print "owner:" owner; exit }
            if (substr(mode, 6, 1) == "w" || substr(mode, 9, 1) == "w") { print "writable:" mode; exit }
            print "ok"
            exit
        }
    ')"
    case "$dir_status" in
        ok)
            ;;
        owner:*)
            fail "${label} '${dir}' is owned by uid ${dir_status#owner:}, not current user (uid ${my_uid})" 1
            ;;
        writable:*)
            fail "${label} '${dir}' is group- or world-writable (${dir_status#writable:}); refusing to install into shared directory" 1
            ;;
        *)
            fail "${label} '${dir}' is not a valid directory" 1
            ;;
    esac
}

check_dir_not_world_writable_unsticky() {
    dir="$1"
    label="$2"
    dir_status="$(LC_ALL=C ls -ldn "$dir" | awk '
        NR == 1 {
            mode = $1
            if (substr(mode, 1, 1) != "d") { print "notdir"; exit }
            other_w = substr(mode, 9, 1)
            sticky = substr(mode, 10, 1)
            if (other_w == "w" && sticky != "t" && sticky != "T") { print "unsticky:" mode; exit }
            print "ok"
            exit
        }
    ')"
    case "$dir_status" in
        ok)
            ;;
        unsticky:*)
            fail "${label} '${dir}' is world-writable without the sticky bit (${dir_status#unsticky:}); refusing unsafe TMPDIR" 1
            ;;
        *)
            fail "${label} '${dir}' is not a valid directory" 1
            ;;
    esac
}

REAL_TMPDIR=""

check_tmpdir_safe() {
    tmp_base="${TMPDIR:-/tmp}"
    real_tmp="$(cd -- "$tmp_base" 2>/dev/null && pwd -P)" \
        || fail "TMPDIR '${tmp_base}' does not exist or is not accessible" 1
    check_dir_not_world_writable_unsticky "$real_tmp" "TMPDIR"
    tmp_parent="$(dirname "$real_tmp")"
    if [ "$tmp_parent" != "$real_tmp" ]; then
        check_dir_not_world_writable_unsticky "$tmp_parent" "TMPDIR parent"
    fi
    REAL_TMPDIR="$real_tmp"
}

TMP_DIR=""
STAGE_BIN=""

cleanup() {
    if [ -n "$STAGE_BIN" ] && [ -e "$STAGE_BIN" ]; then
        rm -f "$STAGE_BIN"
    fi
    STAGE_BIN=""
    if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
        rm -rf "$TMP_DIR"
    fi
    TMP_DIR=""
}
trap cleanup EXIT
trap 'cleanup; exit 129' HUP
trap 'cleanup; exit 130' INT
trap 'cleanup; exit 143' TERM

check_tmpdir_safe

# Validate install directory and target before creating temp files or downloading.
mkdir -p "$INSTALL_DIR"
check_dir_private_owner "$INSTALL_DIR" "HGY_INSTALL_DIR"
TARGET_BIN="${INSTALL_DIR}/hgy"
if [ -d "$TARGET_BIN" ]; then
    fail "install target '${TARGET_BIN}' is an existing directory (or symlink to a directory); refusing to install" 1
fi

# Create the staging directory explicitly under the validated TMPDIR (defaulting to `/tmp`),
# rather than bare `mktemp -d`, so BSD/macOS mktemp honors `TMPDIR` and never falls back to
# `/var/folders/.../T` when `TMPDIR` is unset in sandboxes or CI.
TMP_DIR="$(mktemp -d "${REAL_TMPDIR%/}/hgy-install.XXXXXX")"
chmod 0700 "$TMP_DIR"

PKG_DIR="hgy-${HGY_VERSION}-${TARGET}"
ARCHIVE_NAME="${PKG_DIR}.tar.gz"
SUMS_PATH="${TMP_DIR}/SHA384SUMS"
ARCHIVE_PATH="${TMP_DIR}/${ARCHIVE_NAME}"

download_https() {
    url="$1"
    dest="$2"
    max_time="$3"
    max_size="$4"
    rc=0
    curl -q --globoff --proto '=https' --proto-redir '=https' --tlsv1.2 \
        --max-redirs 5 \
        --connect-timeout 15 --speed-limit 1024 --speed-time 10 \
        --max-time "$max_time" --max-filesize "$max_size" \
        -fsSL -o "$dest" "$url" || rc=$?
    if [ "$rc" -ne 0 ]; then
        if [ "$rc" -eq 28 ]; then
            fail "download timed out for ${url} (curl exit 28; connect, low-speed, or max-time limit exceeded)" 1
        fi
        fail "failed to download ${url} over HTTPS (curl exit ${rc})" 1
    fi
    # Defense-in-depth for curl < 8.4.0 hosts where --max-filesize does not abort chunked bodies.
    downloaded_bytes="$(wc -c < "$dest" | awk '{print $1}')"
    if [ -z "$downloaded_bytes" ] || [ "$downloaded_bytes" -gt "$max_size" ]; then
        rm -f "$dest"
        fail "downloaded file from ${url} exceeded size limit (${max_size} bytes)" 1
    fi
}

download_https "${BASE_URL}/SHA384SUMS" "$SUMS_PATH" 60 1048576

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

download_https "${BASE_URL}/${ARCHIVE_NAME}" "$ARCHIVE_PATH" 1800 268435456

ACTUAL_SHA384="$(compute_sha384 "$ARCHIVE_PATH")"
if ! printf '%s\n' "$ACTUAL_SHA384" | awk 'length($0) == 96 && $0 ~ /^[0-9a-f]+$/ { ok = 1 } END { exit(ok ? 0 : 1) }'; then
    fail "failed to compute valid 96-hex SHA-384 digest for '${ARCHIVE_NAME}'" 1
fi

if [ "$ACTUAL_SHA384" != "$EXPECTED_SHA384" ]; then
    fail "SHA-384 digest mismatch for '${ARCHIVE_NAME}' (expected ${EXPECTED_SHA384}, got ${ACTUAL_SHA384})" 1
fi

# Inspect archive entries before extraction: refuse absolute paths, `..` traversal,
# symlinks, or hardlinks, then extract strictly the single `${PKG_DIR}/hgy` member.
unset TAR_OPTIONS
ARCHIVE_MEMBER="${PKG_DIR}/hgy"
TAR_LIST="$(tar -tzf "$ARCHIVE_PATH")" \
    || fail "failed to inspect '${ARCHIVE_NAME}'" 1
LIST_CHECK="$(printf '%s\n' "$TAR_LIST" | awk -v member="$ARCHIVE_MEMBER" '
    {
        sub(/\r$/, "")
        if ($0 == "") next
        if ($0 ~ /^\//) { err = "abs:" $0; exit }
        if ($0 == ".." || $0 ~ /^\.\.\// || $0 ~ /\/\.\.\// || $0 ~ /\/\.\.$/) { err = "traversal:" $0; exit }
        if ($0 == member) { found = 1 }
    }
    END {
        if (err != "") { print err }
        else if (!found) { print "missing" }
        else { print "ok" }
    }
')"
case "$LIST_CHECK" in
    ok)
        ;;
    abs:*)
        fail "refusing archive '${ARCHIVE_NAME}' containing absolute path '${LIST_CHECK#abs:}'" 1
        ;;
    traversal:*)
        fail "refusing archive '${ARCHIVE_NAME}' containing path traversal '${LIST_CHECK#traversal:}'" 1
        ;;
    *)
        fail "archive '${ARCHIVE_NAME}' does not contain expected member '${ARCHIVE_MEMBER}'" 1
        ;;
esac

TAR_VERBOSE="$(tar -tvzf "$ARCHIVE_PATH")" \
    || fail "failed to inspect archive entry types in '${ARCHIVE_NAME}'" 1
LINK_CHECK="$(printf '%s\n' "$TAR_VERBOSE" | awk '
    /^[lh]/ { bad = 1; exit }
    END { if (bad) print "link"; else print "ok" }
')"
case "$LINK_CHECK" in
    ok)
        ;;
    *)
        fail "refusing archive '${ARCHIVE_NAME}' containing symlink or hardlink entry" 1
        ;;
esac

EXTRACT_DIR="${TMP_DIR}/extract"
mkdir -p "$EXTRACT_DIR"
tar -xzf "$ARCHIVE_PATH" -C "$EXTRACT_DIR" "$ARCHIVE_MEMBER" \
    || fail "failed to extract '${ARCHIVE_MEMBER}' from '${ARCHIVE_NAME}'" 1

EXTRACTED_DIR="${EXTRACT_DIR}/${PKG_DIR}"
EXTRACTED_BIN="${EXTRACTED_DIR}/hgy"
if [ -L "$EXTRACTED_DIR" ] || [ ! -d "$EXTRACTED_DIR" ]; then
    fail "archive '${ARCHIVE_NAME}' package directory '${PKG_DIR}' is missing or is a symlink" 1
fi
if [ ! -f "$EXTRACTED_BIN" ] || [ -L "$EXTRACTED_BIN" ]; then
    fail "archive '${ARCHIVE_NAME}' does not contain regular executable '${PKG_DIR}/hgy'" 1
fi

check_dir_private_owner "$INSTALL_DIR" "HGY_INSTALL_DIR"
if [ -d "$TARGET_BIN" ]; then
    fail "install target '${TARGET_BIN}' is an existing directory (or symlink to a directory); refusing to install" 1
fi
STAGE_BIN="$(mktemp "${INSTALL_DIR}/.hgy.install.XXXXXX")"
cp "$EXTRACTED_BIN" "$STAGE_BIN"
chmod 0755 "$STAGE_BIN"

# Verify the staged binary runs cleanly and reports the exact pinned version
# before atomically replacing any existing install.
EXPECTED_CLI_VERSION="${HGY_VERSION#v}"
VERSION_JSON="$("$STAGE_BIN" version --json 2>/dev/null)" \
    || fail "extracted hgy binary failed self-check ('hgy version --json'); existing installation left untouched" 1
REPORTED_CLI_VERSION="$(printf '%s\n' "$VERSION_JSON" | awk '
    {
        rest = $0
        while (match(rest, /"cli_version"[[:space:]]*:[[:space:]]*"[^"]*"/)) {
            s = substr(rest, RSTART, RLENGTH)
            sub(/^"cli_version"[[:space:]]*:[[:space:]]*"/, "", s)
            sub(/"$/, "", s)
            count++
            ver = s
            rest = substr(rest, RSTART + RLENGTH)
        }
    }
    END {
        if (count == 1 && ver ~ /^[0-9]+\.[0-9]+\.[0-9]+([+-][A-Za-z0-9._-]+)?$/) {
            print ver
        }
    }
')"
if [ -z "$REPORTED_CLI_VERSION" ]; then
    fail "extracted hgy binary did not report a valid cli_version in 'hgy version --json'; existing installation left untouched" 1
fi
if [ "$REPORTED_CLI_VERSION" != "$EXPECTED_CLI_VERSION" ]; then
    fail "extracted hgy binary reported version '${REPORTED_CLI_VERSION}', expected '${EXPECTED_CLI_VERSION}' (pinned ${HGY_VERSION}); existing installation left untouched" 1
fi

mv -f "$STAGE_BIN" "${INSTALL_DIR}/hgy"
STAGE_BIN=""

case ":${PATH:-}:" in
    *":${INSTALL_DIR}:"*)
        ;;
    *)
        printf 'Installed hgy to %s/hgy (add %s to your PATH to invoke `hgy` directly).\n' "$INSTALL_DIR" "$INSTALL_DIR" >&2
        ;;
esac

"${INSTALL_DIR}/hgy" version
