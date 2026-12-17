#!/bin/sh
# Non-root POSIX sh installer for the Hyperground (`hgy`) CLI release archives.
#
# Requires an explicit HTTPS release base URL (`HGY_RELEASE_BASE_URL`, no default).
# Downloads `SHA384SUMS` and the platform tarball strictly over HTTPS (TLS >= 1.2)
# with bounded connect, low-speed, and total transfer timeouts. When an `openssl`
# with ML-DSA-87 support is present, also downloads `SHA384SUMS.mldsa87.sig` and
# verifies its ML-DSA-87 signature (`bba-release-checksums-v1`) against the pinned
# Hyperground release public key before trusting `SHA384SUMS`; otherwise prints a
# clear warning naming that the ML-DSA-87 signature check was skipped (SHA-384 over
# HTTPS still applies). Requires exactly one `SHA384SUMS` line matching the exact
# archive filename, verifies the SHA-384 digest, extracts in a private temp directory,
# stages and verifies `hgy version --json` matches the pinned `HGY_VERSION` before
# atomically replacing `${HGY_INSTALL_DIR:-$HOME/.local/bin}/hgy` without touching
# any existing install on failure, safely adds the default `~/.local/bin` install
# directory to `PATH` (or prints a shell-escaped instruction without modifying profiles
# for custom directories or unsafe targets), and finishes with `hgy version`.

set -eu
umask 022

HGY_VERSION="v0.1.7"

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

NL='
'

string_has_colon() {
    case "$1" in
        *:*) return 0 ;;
        *) return 1 ;;
    esac
}

string_has_ctrl() {
    case "$1" in
        *"$NL"*) return 0 ;;
    esac
    orig_len="$(printf '%sx' "$1" | LC_ALL=C wc -c | awk '{print $1}')"
    clean_len="$(printf '%sx' "$1" | LC_ALL=C tr -d '[:cntrl:]' | LC_ALL=C wc -c | awk '{print $1}')"
    [ "$orig_len" != "$clean_len" ]
}

# Reject whitespace or control characters (including embedded newlines) in HGY_RELEASE_BASE_URL
# before invoking curl.
if string_has_ctrl "$HGY_RELEASE_BASE_URL" \
    || printf '%s' "$HGY_RELEASE_BASE_URL" | LC_ALL=C grep -q '[[:space:][:cntrl:]]'; then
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
require_cmd cat
require_cmd wc
require_cmd cp
require_cmd chmod
require_cmd mv
require_cmd ls
require_cmd id
require_cmd dirname
require_cmd tr
require_cmd tail
require_cmd od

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
    IS_DEFAULT_INSTALL_DIR=0
else
    if [ -z "${HOME:-}" ]; then
        fail "HOME is unset and HGY_INSTALL_DIR is not set" 2
    fi
    INSTALL_DIR="${HOME}/.local/bin"
    IS_DEFAULT_INSTALL_DIR=1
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

# Pinned Hyperground Official Release Signing Public Key (NIST FIPS 204 ML-DSA-87,
# open/RELEASE_SIGNING_KEY.pub wrapped in RFC 9881 SubjectPublicKeyInfo DER/PEM).
# Never fetched from HGY_RELEASE_BASE_URL.
write_pinned_release_pubkey_pem() {
    cat <<'PUBKEY_EOF' > "$1"
-----BEGIN PUBLIC KEY-----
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
UjankqrkGC50UYkuo4O9l2lT1muU6A==
-----END PUBLIC KEY-----
PUBKEY_EOF
}

write_u32_be() {
    u32_n="$1"
    u32_o0="$(printf '%03o' $(( (u32_n / 16777216) % 256 )))"
    u32_o1="$(printf '%03o' $(( (u32_n / 65536) % 256 )))"
    u32_o2="$(printf '%03o' $(( (u32_n / 256) % 256 )))"
    u32_o3="$(printf '%03o' $(( u32_n % 256 )))"
    printf '%b' "\\0${u32_o0}\\0${u32_o1}\\0${u32_o2}\\0${u32_o3}"
}

openssl_supports_mldsa87() {
    command -v openssl >/dev/null 2>&1 || return 1
    openssl list -signature-algorithms 2>/dev/null | LC_ALL=C grep -qi 'ML-DSA-87'
}

# Verify the ML-DSA-87 signature on SHA384SUMS (`bba-release-checksums-v1`) whenever an
# `openssl` with ML-DSA-87 support is present. Detect algorithm support independently of
# loading the pinned key so key-load errors on an ML-DSA-87-capable OpenSSL are always fatal
# rather than silently downgrading to checksum-only. When OpenSSL lacks ML-DSA-87, warn
# clearly about what was not checked (SHA-384 over HTTPS still applies).
if openssl_supports_mldsa87; then
    PUBKEY_PEM="${TMP_DIR}/release-pubkey.pem"
    write_pinned_release_pubkey_pem "$PUBKEY_PEM"
    if ! openssl pkey -pubin -inform PEM -in "$PUBKEY_PEM" -noout >/dev/null 2>&1; then
        fail "openssl supports ML-DSA-87, but failed to load the pinned Hyperground release public key; refusing to install (existing installation left untouched)" 1
    fi
    SUMS_BYTES="$(wc -c < "$SUMS_PATH" | awk '{print $1}')"
    if [ -z "$SUMS_BYTES" ] || [ "$SUMS_BYTES" -lt 1 ] || [ "$SUMS_BYTES" -gt 262144 ]; then
        fail "SHA384SUMS size (${SUMS_BYTES:-0} bytes) outside 1..=262144 byte signed manifest limit" 1
    fi
    SIG_PATH="${TMP_DIR}/SHA384SUMS.mldsa87.sig"
    SIG_RAW="${TMP_DIR}/SHA384SUMS.mldsa87.sig.raw"
    MSG_PATH="${TMP_DIR}/release-checksums-msg.bin"
    download_https "${BASE_URL}/SHA384SUMS.mldsa87.sig" "$SIG_PATH" 60 16384
    SIG_FILE_BYTES="$(wc -c < "$SIG_PATH" | awk '{print $1}')"
    if [ "$SIG_FILE_BYTES" = "4627" ]; then
        cp "$SIG_PATH" "$SIG_RAW"
    else
        if ! awk '{ gsub(/[[:space:]]+/, ""); printf "%s", $0 }' "$SIG_PATH" \
            | openssl base64 -d -A > "$SIG_RAW" 2>/dev/null; then
            fail "failed to decode SHA384SUMS.mldsa87.sig as base64 ML-DSA-87 signature" 1
        fi
    fi
    SIG_RAW_BYTES="$(wc -c < "$SIG_RAW" | awk '{print $1}')"
    if [ "$SIG_RAW_BYTES" != "4627" ]; then
        fail "invalid ML-DSA-87 signature length in SHA384SUMS.mldsa87.sig (expected 4627 bytes, got ${SIG_RAW_BYTES:-0})" 1
    fi
    VER_BYTES="$(printf '%s' "$HGY_VERSION" | wc -c | awk '{print $1}')"
    {
        printf 'bba-release-checksums-v1'
        # NUL (0x00) || PROTOCOL_VERSION u16 BE (0x0001) || CipherSuiteId::MlDsa87 u16 BE (0x0101)
        printf '%b' '\0000\0000\0001\0001\0001'
        write_u32_be "$VER_BYTES"
        printf '%s' "$HGY_VERSION"
        write_u32_be "$SUMS_BYTES"
        cat "$SUMS_PATH"
    } > "$MSG_PATH"
    if ! openssl pkeyutl -verify -rawin -pubin -keyform PEM -inkey "$PUBKEY_PEM" \
        -in "$MSG_PATH" -sigfile "$SIG_RAW" >/dev/null 2>&1; then
        fail "ML-DSA-87 signature verification failed for SHA384SUMS (${HGY_VERSION}); refusing to install (existing installation left untouched)" 1
    fi
    printf 'Verified SHA384SUMS ML-DSA-87 signature with OpenSSL against the pinned Hyperground release key.\n' >&2
else
    printf 'warning: openssl with ML-DSA-87 support was not found; skipped ML-DSA-87 signature verification of SHA384SUMS (archive SHA-384 verification against SHA384SUMS over HTTPS still applies).\n' >&2
fi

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

quote_posix_single() {
    printf "'%s'" "$(printf '%s' "$1" | LC_ALL=C awk '
        BEGIN { sq = sprintf("%c", 39); bs = sprintf("%c", 92) }
        {
            n = length($0)
            for (i = 1; i <= n; i++) {
                c = substr($0, i, 1)
                if (c == sq) printf "%s", sq bs sq sq
                else printf "%s", c
            }
        }
    ')"
}

quote_fish_single() {
    printf "'%s'" "$(printf '%s' "$1" | LC_ALL=C awk '
        BEGIN { sq = sprintf("%c", 39); bs = sprintf("%c", 92) }
        {
            n = length($0)
            for (i = 1; i <= n; i++) {
                c = substr($0, i, 1)
                if (c == bs) printf "%s", bs bs
                else if (c == sq) printf "%s", bs sq
                else printf "%s", c
            }
        }
    ')"
}

quote_csh_single() {
    printf "'%s'" "$(printf '%s' "$1" | LC_ALL=C awk '
        BEGIN { sq = sprintf("%c", 39); bs = sprintf("%c", 92) }
        {
            n = length($0)
            for (i = 1; i <= n; i++) {
                c = substr($0, i, 1)
                if (c == sq) printf "%s", sq bs sq sq
                else if (c == "!") printf "%s", sq bs "!" sq
                else printf "%s", c
            }
        }
    ')"
}

is_path_entry_safe_dir() {
    # Validate a single physical directory against local replacement:
    # - role="leaf": must be a directory owned by current uid, neither group- nor world-writable.
    # - role="ancestor": must be a directory owned by uid 0 or current uid, and either neither
    #   group- nor world-writable, OR owned by uid 0 with the sticky bit set (e.g. /tmp 1777).
    chk_d="$1"
    chk_role="$2"
    chk_uid="$(id -u)"
    chk_status="$(LC_ALL=C ls -ldn -- "$chk_d" 2>/dev/null | awk -v uid="$chk_uid" -v role="$chk_role" '
        NR == 1 {
            mode = $1
            owner = $3
            if (substr(mode, 1, 1) != "d") { print "bad"; exit }
            gw = substr(mode, 6, 1)
            ow = substr(mode, 9, 1)
            st = substr(mode, 10, 1)
            if (role == "leaf") {
                if (owner != uid || gw == "w" || ow == "w") { print "bad"; exit }
                print "ok"; exit
            }
            if (owner != uid && owner != "0") { print "bad"; exit }
            if (gw == "w" || ow == "w") {
                if (owner == "0" && (st == "t" || st == "T")) {
                    print "ok"; exit
                }
                print "bad"; exit
            }
            print "ok"; exit
        }
    ')"
    [ "$chk_status" = "ok" ]
}

is_dir_and_ancestors_safe() {
    walk_dir="$1"
    [ -n "$walk_dir" ] || return 1
    string_has_ctrl "$walk_dir" && return 1
    walk_real="$(cd -- "$walk_dir" 2>/dev/null && pwd -P)" || return 1
    string_has_ctrl "$walk_real" && return 1
    is_path_entry_safe_dir "$walk_real" "leaf" || return 1
    cur="$walk_real"
    while [ "$cur" != "/" ]; do
        parent="$(dirname -- "$cur")"
        if [ "$parent" = "$cur" ]; then
            break
        fi
        is_path_entry_safe_dir "$parent" "ancestor" || return 1
        cur="$parent"
    done
    return 0
}

is_logical_path_symlinks_safe() {
    l_path="$1"
    case "$l_path" in
        /*) ;;
        *) return 1 ;;
    esac
    l_uid="$(id -u)"
    cur="$l_path"
    while [ "$cur" != "/" ]; do
        if [ -L "$cur" ]; then
            link_ok="$(LC_ALL=C ls -ldn -- "$cur" 2>/dev/null | awk -v uid="$l_uid" '
                NR == 1 {
                    owner = $3
                    if (owner == uid || owner == "0") { print "ok"; exit }
                    print "bad"; exit
                }
            ')"
            [ "$link_ok" = "ok" ] || return 1
            link_parent="$(dirname -- "$cur")"
            is_path_entry_safe_dir "$link_parent" "ancestor" || return 1
        fi
        parent="$(dirname -- "$cur")"
        if [ "$parent" = "$cur" ]; then
            break
        fi
        cur="$parent"
    done
    return 0
}

is_profile_file_safe_to_edit() {
    prof_path="$1"
    string_has_ctrl "$prof_path" && return 1
    if [ -L "$prof_path" ]; then
        return 1
    fi
    prof_parent="$(dirname -- "$prof_path")"
    [ -d "$prof_parent" ] && [ ! -L "$prof_parent" ] || return 1
    is_dir_and_ancestors_safe "$prof_parent" || return 1
    if [ -e "$prof_path" ]; then
        [ -f "$prof_path" ] && [ -r "$prof_path" ] && [ -w "$prof_path" ] || return 1
        prof_uid="$(id -u)"
        prof_status="$(LC_ALL=C ls -ldn -- "$prof_path" 2>/dev/null | awk -v uid="$prof_uid" '
            NR == 1 {
                mode = $1
                owner = $3
                if (substr(mode, 1, 1) != "-") { print "bad"; exit }
                if (owner != uid) { print "bad"; exit }
                if (substr(mode, 6, 1) == "w" || substr(mode, 9, 1) == "w") { print "bad"; exit }
                print "ok"
                exit
            }
        ')"
        [ "$prof_status" = "ok" ]
    else
        [ -w "$prof_parent" ]
    fi
}

append_path_line_if_safe() {
    prof_path="$1"
    export_line="$2"
    is_profile_file_safe_to_edit "$prof_path" || return 1
    if [ -e "$prof_path" ]; then
        grep_rc=0
        LC_ALL=C grep -Fqx -- "$export_line" "$prof_path" >/dev/null 2>&1 || grep_rc=$?
        if [ "$grep_rc" -eq 0 ]; then
            return 0
        elif [ "$grep_rc" -ne 1 ]; then
            return 1
        fi
        if [ -s "$prof_path" ]; then
            last_byte_hex="$(tail -c 1 "$prof_path" 2>/dev/null | od -An -tx1 | tr -d '[:space:]')" || return 1
            if [ -z "$last_byte_hex" ]; then
                return 1
            fi
            if [ "$last_byte_hex" != "0a" ]; then
                printf '\n' >> "$prof_path" || return 1
            fi
        fi
    fi
    printf '# Added by Hyperground hgy installer\n%s\n' "$export_line" >> "$prof_path" || return 1
    return 0
}

ensure_private_subdir() {
    sub_dir="$1"
    string_has_ctrl "$sub_dir" && return 1
    if [ -L "$sub_dir" ]; then
        return 1
    fi
    if [ -d "$sub_dir" ]; then
        [ -w "$sub_dir" ] && is_dir_and_ancestors_safe "$sub_dir"
        return $?
    fi
    if [ -e "$sub_dir" ]; then
        return 1
    fi
    sub_parent="$(dirname -- "$sub_dir")"
    [ -d "$sub_parent" ] && [ ! -L "$sub_parent" ] && [ -w "$sub_parent" ] \
        && is_dir_and_ancestors_safe "$sub_parent" || return 1
    mkdir -- "$sub_dir" 2>/dev/null || return 1
    is_dir_and_ancestors_safe "$sub_dir"
}

zshenv_mentions_zdotdir() {
    zenv_file="$1"
    [ -r "$zenv_file" ] || return 0
    LC_ALL=C awk '
        {
            sub(/#.*/, "")
            if ($0 ~ /(^|[^A-Za-z0-9_])ZDOTDIR([^A-Za-z0-9_]|$)/) {
                found = 1
                exit
            }
        }
        END { exit(found ? 0 : 1) }
    ' "$zenv_file" 2>/dev/null
}

configure_shell_path() {
    inst_dir="$1"
    is_default_dir="$2"
    if [ "$inst_dir" != "/" ]; then
        inst_dir="${inst_dir%/}"
    fi
    real_inst="$(cd -- "$inst_dir" 2>/dev/null && pwd -P)" || return 0

    # Check if already on PATH (skip check if path contains ':' or control chars to avoid
    # false matches against empty or split PATH components).
    if ! string_has_ctrl "$real_inst" && ! string_has_colon "$real_inst"; then
        case ":${PATH:-}:" in
            *":${real_inst}:"*|*":${real_inst}/:"*)
                return 0
                ;;
        esac
    fi
    if ! string_has_ctrl "$inst_dir" && ! string_has_colon "$inst_dir"; then
        case ":${PATH:-}:" in
            *":${inst_dir}:"*|*":${inst_dir}/:"*)
                return 0
                ;;
        esac
    fi

    shell_name="${SHELL:-}"
    shell_name="${shell_name##*/}"
    home_clean="${HOME:-}"
    if [ -n "$home_clean" ] && [ "$home_clean" != "/" ]; then
        home_clean="${home_clean%/}"
    fi

    # Classify whether the resolved install directory is safe to place on PATH at all.
    unsafe_path_reason=""
    if string_has_ctrl "$real_inst"; then
        unsafe_path_reason="ctrl"
    elif string_has_colon "$real_inst"; then
        unsafe_path_reason="directory path contains ':' (which introduces an empty PATH component)"
    elif ! is_dir_and_ancestors_safe "$real_inst"; then
        unsafe_path_reason="directory or an ancestor directory is group/world-writable or owned by another user"
    fi

    if [ -n "$unsafe_path_reason" ]; then
        if [ "$unsafe_path_reason" = "ctrl" ]; then
            printf 'Installed hgy to your configured install directory, which contains control characters and cannot safely be added to PATH (shell profile was not modified).\n' >&2
            printf 'Invoke the installed hgy binary by its absolute path instead.\n' >&2
        else
            abs_bin="${real_inst}/hgy"
            case "$shell_name" in
                fish) abs_bin_q="$(quote_fish_single "$abs_bin")" ;;
                csh|tcsh) abs_bin_q="$(quote_csh_single "$abs_bin")" ;;
                *) abs_bin_q="$(quote_posix_single "$abs_bin")" ;;
            esac
            printf 'Installed hgy to %s/hgy, which cannot safely be added to PATH (%s; shell profile was not modified).\n' "$real_inst" "$unsafe_path_reason" >&2
            printf 'Invoke hgy by its absolute path instead:\n  %s --version\n' "$abs_bin_q" >&2
        fi
        return 0
    fi

    # Only auto-edit shell startup files for the default `$HOME/.local/bin` directory after
    # verifying that `$HOME`, `.local`, `.local/bin`, and all ancestors/symlinks are safe.
    allow_auto_edit=0
    if [ "${HGY_NO_MODIFY_PATH:-0}" != "1" ] \
        && [ "$is_default_dir" -eq 1 ] \
        && [ -n "$home_clean" ] \
        && ! string_has_ctrl "$home_clean" \
        && ! string_has_colon "$home_clean" \
        && [ ! -L "${home_clean}/.local" ] \
        && [ ! -L "${home_clean}/.local/bin" ] \
        && is_logical_path_symlinks_safe "$home_clean"; then
        real_home="$(cd -- "$home_clean" 2>/dev/null && pwd -P)" || real_home=""
        if [ -n "$real_home" ] \
            && [ "$real_inst" = "${real_home}/.local/bin" ] \
            && is_path_entry_safe_dir "$real_home" "leaf" \
            && is_path_entry_safe_dir "${real_home}/.local" "leaf"; then
            allow_auto_edit=1
        fi
    fi

    if [ "$is_default_dir" -eq 1 ] && [ -n "$home_clean" ] && ! string_has_ctrl "$home_clean" && ! string_has_colon "$home_clean"; then
        posix_line='case ":${PATH:-}:" in *":$HOME/.local/bin:"*) ;; *) export PATH="$HOME/.local/bin${PATH:+:$PATH}" ;; esac'
        fish_line='contains -- "$HOME/.local/bin" $PATH; or set -gx PATH "$HOME/.local/bin" $PATH'
        csh_line='if ( ! $?PATH ) setenv PATH ""; if ( ":${PATH}:" !~ *":${HOME}/.local/bin:"* ) set path = ( "${HOME}/.local/bin" $path:q )'
    else
        posix_q="$(quote_posix_single "$real_inst")"
        fish_q="$(quote_fish_single "$real_inst")"
        csh_q="$(quote_csh_single "$real_inst")"
        posix_line="case \":\${PATH:-}:\" in *\":\"${posix_q}\":\"*) ;; *) export PATH=${posix_q}\"\${PATH:+:\$PATH}\" ;; esac"
        fish_line="contains -- ${fish_q} \$PATH; or set -gx PATH ${fish_q} \$PATH"
        csh_line="if ( ! \$?PATH ) setenv PATH \"\"; if ( \":\${PATH}:\" !~ *\":\"${csh_q}\":\"* ) set path = ( ${csh_q} \$path:q )"
    fi

    # Resolve real shell startup files first so both auto-edit and manual fallback match the
    # files the user's shell actually reads.
    skip_reason=""
    z_base=""
    z_can_edit=0
    bash_login_prof=""
    fish_cfg_root=""
    fish_xdg_set=0

    case "$shell_name" in
        fish)
            display_line="$fish_line"
            case "${XDG_CONFIG_HOME:-}" in
                /*)
                    fish_xdg_set=1
                    fish_cfg_root="${XDG_CONFIG_HOME%/}"
                    if [ -z "$fish_cfg_root" ]; then
                        fish_cfg_root="/"
                    fi
                    suggested_profile='$XDG_CONFIG_HOME/fish/conf.d/hgy.fish'
                    ;;
                *)
                    fish_cfg_root="${home_clean}/.config"
                    suggested_profile='$HOME/.config/fish/conf.d/hgy.fish'
                    ;;
            esac
            ;;
        csh|tcsh)
            display_line="$csh_line"
            suggested_profile="\$HOME/.${shell_name}rc"
            ;;
        zsh)
            display_line="$posix_line"
            if [ -n "${ZDOTDIR:-}" ]; then
                z_base="${ZDOTDIR%/}"
                if [ -z "$z_base" ]; then
                    z_base="/"
                fi
                suggested_profile='$ZDOTDIR/.zshrc and $ZDOTDIR/.zprofile'
                case "$z_base" in
                    /*)
                        if ! string_has_ctrl "$z_base" \
                            && [ -d "$z_base" ] \
                            && [ ! -L "$z_base" ] \
                            && is_logical_path_symlinks_safe "$z_base" \
                            && is_dir_and_ancestors_safe "$z_base"; then
                            z_can_edit=1
                        fi
                        ;;
                esac
            elif [ -n "$home_clean" ] && { [ -e "${home_clean}/.zshenv" ] || [ -L "${home_clean}/.zshenv" ]; } \
                && zshenv_mentions_zdotdir "${home_clean}/.zshenv"; then
                suggested_profile='${ZDOTDIR:-$HOME}/.zshrc and ${ZDOTDIR:-$HOME}/.zprofile'
                skip_reason='$HOME/.zshenv references ZDOTDIR (or is unreadable), so zsh may read startup files outside $HOME'
            else
                z_base="$home_clean"
                suggested_profile='$HOME/.zshrc and $HOME/.zprofile'
                z_can_edit=1
            fi
            ;;
        bash)
            display_line="$posix_line"
            if [ -n "$home_clean" ] && { [ -e "${home_clean}/.bash_profile" ] || [ -L "${home_clean}/.bash_profile" ]; }; then
                bash_login_prof="${home_clean}/.bash_profile"
                suggested_profile='$HOME/.bashrc and $HOME/.bash_profile'
            elif [ -n "$home_clean" ] && { [ -e "${home_clean}/.bash_login" ] || [ -L "${home_clean}/.bash_login" ]; }; then
                bash_login_prof="${home_clean}/.bash_login"
                suggested_profile='$HOME/.bashrc and $HOME/.bash_login'
            else
                bash_login_prof="${home_clean}/.profile"
                suggested_profile='$HOME/.bashrc and $HOME/.profile'
            fi
            ;;
        *)
            display_line="$posix_line"
            suggested_profile='$HOME/.profile'
            ;;
    esac

    updated_list=""
    all_targets_ok=0
    if [ "$allow_auto_edit" -eq 1 ]; then
        case "$shell_name" in
            zsh)
                if [ "$z_can_edit" -eq 1 ] && [ -n "$z_base" ]; then
                    z_ok=1
                    for z_prof in "${z_base}/.zshrc" "${z_base}/.zprofile"; do
                        if append_path_line_if_safe "$z_prof" "$posix_line"; then
                            if [ -n "$updated_list" ]; then
                                updated_list="${updated_list}, ${z_prof}"
                            else
                                updated_list="$z_prof"
                            fi
                        else
                            z_ok=0
                        fi
                    done
                    if [ "$z_ok" -eq 1 ] && [ -n "$updated_list" ]; then
                        all_targets_ok=1
                    fi
                fi
                ;;
            bash)
                b_ok=1
                for b_prof in "${home_clean}/.bashrc" "$bash_login_prof"; do
                    if append_path_line_if_safe "$b_prof" "$posix_line"; then
                        if [ -n "$updated_list" ]; then
                            updated_list="${updated_list}, ${b_prof}"
                        else
                            updated_list="$b_prof"
                        fi
                    else
                        b_ok=0
                    fi
                done
                if [ "$b_ok" -eq 1 ] && [ -n "$updated_list" ]; then
                    all_targets_ok=1
                fi
                ;;
            fish)
                if [ -n "$fish_cfg_root" ] \
                    && ! string_has_ctrl "$fish_cfg_root" \
                    && { [ "$fish_xdg_set" -eq 0 ] || { [ ! -L "$fish_cfg_root" ] && is_logical_path_symlinks_safe "$fish_cfg_root"; }; } \
                    && ensure_private_subdir "$fish_cfg_root" \
                    && ensure_private_subdir "${fish_cfg_root}/fish" \
                    && ensure_private_subdir "${fish_cfg_root}/fish/conf.d"; then
                    f_prof="${fish_cfg_root}/fish/conf.d/hgy.fish"
                    if append_path_line_if_safe "$f_prof" "$fish_line"; then
                        updated_list="$f_prof"
                        all_targets_ok=1
                    fi
                fi
                ;;
            sh|dash|ash|ksh|mksh|"")
                s_prof="${home_clean}/.profile"
                if append_path_line_if_safe "$s_prof" "$posix_line"; then
                    updated_list="$s_prof"
                    all_targets_ok=1
                fi
                ;;
            *)
                all_targets_ok=0
                ;;
        esac
    fi

    if [ "$all_targets_ok" -eq 1 ]; then
        printf 'Added %s to PATH in %s.\n' "$real_inst" "$updated_list" >&2
        printf 'Start a new shell (or run `%s`) so `hgy --version` works directly.\n' "$display_line" >&2
    elif [ -n "$updated_list" ]; then
        printf 'Added %s to PATH in %s (other shell profile files were left untouched).\n' "$real_inst" "$updated_list" >&2
        printf 'Start a new shell or add this line to your shell profile (%s):\n  %s\n' "$suggested_profile" "$display_line" >&2
    elif [ -n "$skip_reason" ]; then
        printf 'Installed hgy to %s/hgy, which is not on your PATH (shell profile was not modified: %s).\n' "$real_inst" "$skip_reason" >&2
        printf 'Add this line to your shell profile (%s) and run it in your current shell:\n  %s\n' "$suggested_profile" "$display_line" >&2
    else
        printf 'Installed hgy to %s/hgy, which is not on your PATH (shell profile was not modified).\n' "$real_inst" >&2
        printf 'Add this line to your shell profile (%s) and run it in your current shell:\n  %s\n' "$suggested_profile" "$display_line" >&2
    fi
}

configure_shell_path "$INSTALL_DIR" "$IS_DEFAULT_INSTALL_DIR"

"${INSTALL_DIR}/hgy" version
