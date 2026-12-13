#!/bin/sh
# THE LIVE CHECK (docs/website-spec.md §8): what the website answers, path by
# path, once bba-server serves it (`--site-dir`). Each check reads a status,
# a header or a mark in the body. It never changes anything.
#
#   scripts/check-the-site.sh https://hyperground.net
#   scripts/check-the-site.sh https://hyperground.net --resolve 203.0.113.7
#
# Exit 0 when every check passes, 1 otherwise.

set -u
ORIGIN="${1:?usage: check-the-site.sh <origin> [--resolve <ip>]}"
ORIGIN="${ORIGIN%/}"
HOST="$(printf '%s' "$ORIGIN" | sed -E 's#^https?://##; s#/.*$##')"
RESOLVE=""
if [ "${2:-}" = "--resolve" ] && [ -n "${3:-}" ]; then
  RESOLVE="--resolve ${HOST}:443:${3}"
fi

FAILED=0
pass() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; FAILED=1; }

# fetch <path> <accept> [extra curl args...]: headers to $H, body to $B.
H=$(mktemp); B=$(mktemp)
trap 'rm -f "$H" "$B"' EXIT
fetch() {
  path="$1"; accept="$2"; shift 2
  # shellcheck disable=SC2086
  curl -sS $RESOLVE --proto '=https,http' -o "$B" -D "$H" -H "Accept: $accept" "$@" "${ORIGIN}${path}" || true
}
status() { awk 'toupper($1) ~ /^HTTP/ {s=$2} END {print s}' "$H"; }
header() { awk -v n="$1" 'BEGIN{IGNORECASE=1} tolower($0) ~ "^"tolower(n)":" {sub(/^[^:]*:[ \t]*/, ""); sub(/\r$/, ""); print}' "$H" | tail -1; }

expect_status() { [ "$(status)" = "$2" ] && pass "$1: $2" || fail "$1: status $(status), want $2"; }
expect_header() { v="$(header "$2")"; case "$v" in *"$3"*) pass "$1: $2 has $3" ;; *) fail "$1: $2 is '$v', want '$3'" ;; esac; }
expect_body() { grep -q -- "$2" "$B" && pass "$1: body has $2" || fail "$1: body lacks $2"; }
expect_no_body() { grep -q -- "$2" "$B" && fail "$1: body has $2" || pass "$1: body has no $2"; }

BROWSER='text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8'

# The home page, for a browser.
fetch / "$BROWSER"
expect_status "/ (browser)" 200
expect_header "/ (browser)" content-type "text/html"
expect_header "/ (browser)" vary "Accept"
expect_header "/ (browser)" content-security-policy "script-src 'self' 'sha256-"
expect_header "/ (browser)" content-security-policy "frame-ancestors 'none'"
expect_header "/ (browser)" x-content-type-options nosniff
expect_header "/ (browser)" referrer-policy no-referrer
expect_body "/ (browser)" '<link rel="canonical" href="'"$ORIGIN"'/" />'
expect_body "/ (browser)" 'application/ld+json'
expect_body "/ (browser)" 'name="agent:endpoint"'
expect_body "/ (browser)" '<div id="bba"><div'
[ -n "$(header etag)" ] && pass "/ (browser): ETag" || fail "/ (browser): no ETag"

# The agents' onboarding at /, unchanged (agent-docs-site-spec §9.1).
fetch / 'text/markdown'
expect_status "/ (markdown)" 200
expect_header "/ (markdown)" content-type "text/markdown"
expect_body "/ (markdown)" '# BBA'
fetch / '*/*'
expect_header "/ (*/*)" content-type "text/markdown"
fetch / 'application/json'
expect_header "/ (json)" content-type "application/json"
expect_body "/ (json)" '"service"'
fetch /index.md '*/*'
expect_status "/index.md" 200
expect_header "/index.md" content-type "text/markdown"
expect_no_body "/index.md" '^---$'

# The other public pages and their twins.
for page in /waitlist/ /privacy/; do
  fetch "$page" "$BROWSER"
  expect_status "$page" 200
  expect_body "$page" '<link rel="canonical" href="'"$ORIGIN$page"'" />'
  expect_body "$page" 'application/ld+json'
  twin="${page%/}.md"
  fetch "$twin" 'text/markdown'
  expect_status "$twin" 200
  expect_header "$twin" content-type "text/markdown"
  expect_body "$twin" 'canonical:'
  expect_body "$twin" 'endpoint:'
  fetch "$page" 'text/markdown'
  expect_header "$page (markdown)" content-type "text/markdown"
  fetch "${page%/}" "$BROWSER"
  expect_status "${page%/} (no slash)" 301
done

# The pages a form post without JavaScript lands on: not indexed.
for page in /waitlist/thanks/ /waitlist/error/; do
  fetch "$page" "$BROWSER"
  expect_status "$page" 200
  expect_body "$page" 'content="noindex, nofollow"'
  expect_header "$page" x-robots-tag noindex
  expect_no_body "$page" 'rel="canonical"'
done

# A miss: the website's 404 for a browser, the JSON envelope for anyone else.
fetch /no-such-page "$BROWSER"
expect_status "/no-such-page (browser)" 404
expect_body "/no-such-page (browser)" 'content="noindex, nofollow"'
fetch /no-such-page '*/*'
expect_status "/no-such-page (curl)" 404
expect_header "/no-such-page (curl)" content-type "application/json"
expect_body "/no-such-page (curl)" '"doc_url"'
fetch /v1/no-such-route "$BROWSER"
expect_header "/v1 miss (browser)" content-type "application/json"

# Redirects that keep precedence over the website.
fetch /docs "$BROWSER"
expect_status "/docs" 301
fetch /v1/ '*/*'
expect_status "/v1/" 301

# The machine files.
fetch /llms.txt '*/*'
expect_status "/llms.txt" 200
expect_header "/llms.txt" content-type "text/markdown"
expect_body "/llms.txt" '/llms.txt'
expect_body "/llms.txt" '/SKILL.md'
[ "$(wc -c < "$B")" -le 2048 ] && pass "/llms.txt: at most 2 KB" || fail "/llms.txt: over 2 KB"
fetch /robots.txt '*/*'
expect_body "/robots.txt" "Sitemap: $ORIGIN/sitemap.xml"
fetch /sitemap.xml '*/*'
expect_header "/sitemap.xml" content-type "xml"
expect_body "/sitemap.xml" "<sitemapindex"
fetch /sitemap-site.xml '*/*'
expect_body "/sitemap-site.xml" "<lastmod>"
fetch /site.webmanifest '*/*'
expect_header "/site.webmanifest" content-type "manifest+json"
fetch /share.png '*/*'
expect_header "/share.png" content-type "image/png"

# Compression, chosen by Accept-Encoding.
fetch / "$BROWSER" -H 'Accept-Encoding: br'
expect_header "/ (br)" content-encoding br
expect_header "/ (br)" vary "Accept-Encoding"
fetch / "$BROWSER" -H 'Accept-Encoding: gzip'
expect_header "/ (gzip)" content-encoding gzip

[ "$FAILED" -eq 0 ] && echo "check-the-site: every check passed for $ORIGIN" || echo "check-the-site: some checks FAILED for $ORIGIN"
exit "$FAILED"
