#!/bin/sh
# Hermetic tests for website/public/install.sh (no network access required).

set -eu

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
INSTALL_SH="$REPO_ROOT/website/public/install.sh"

TMP_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/cinch-install-test.XXXXXX")"
trap 'rm -rf "$TMP_ROOT"' EXIT

fail() {
  printf 'FAIL: %s\n' "$*" >&2
  exit 1
}

# 1. POSIX syntax check + truncation-safety invariant (final line invokes main)
sh -n "$INSTALL_SH"
last_line="$(awk 'NF > 0 { line = $0 } END { print line }' "$INSTALL_SH")"
[ "$last_line" = 'main "$@"' ] \
  || fail "expected final executable line to be 'main \"\$@\"', got: $last_line"
echo "PASS [syntax + main-at-end truncation guard]"

# 2. --help exits 0 and prints usage
help_out="$(sh "$INSTALL_SH" --help)"
printf '%s\n' "$help_out" | grep -q 'Usage: install.sh' || fail "--help missing usage"

# Determine host system matching install.sh so smoke checks run natively.
host_os="$(uname -s)"
host_arch="$(uname -m)"
case "$host_os:$host_arch" in
  Darwin:arm64|Darwin:aarch64) HOST_SYS="aarch64-darwin" ;;
  Darwin:x86_64) HOST_SYS="aarch64-darwin" ;;
  Linux:x86_64|Linux:amd64) HOST_SYS="x86_64-linux" ;;
  Linux:aarch64|Linux:arm64) HOST_SYS="aarch64-linux" ;;
  *) fail "unsupported test host: $host_os:$host_arch" ;;
esac

sha256_of() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    sha256sum "$1" | awk '{print $1}'
  fi
}

BIN_NAME="cinch-$HOST_SYS"
OLD_TAG="nightly-20261201-111111111111-100"
NEW_TAG="nightly-20261218-aaaaaaaaaaaa-200"
BAD_TAG="nightly-20261219-bbbbbbbbbbbb-300"
MALFORMED_SHA_TAG="nightly-20261219-cccccccccccc-301"

FIXTURES="$TMP_ROOT/fixtures"
mkdir -p "$FIXTURES/download/$OLD_TAG" "$FIXTURES/download/$NEW_TAG" \
  "$FIXTURES/download/$BAD_TAG" "$FIXTURES/download/$MALFORMED_SHA_TAG"

# Fake native executable that implements `--check <src> <out>` cleanly.
cat > "$FIXTURES/download/$NEW_TAG/$BIN_NAME" <<'EOF'
#!/bin/sh
if [ "${1:-}" = "--check" ] && [ -f "${2:-}" ]; then
  exit 0
fi
printf 'fake-cinch-new\n'
EOF
chmod 755 "$FIXTURES/download/$NEW_TAG/$BIN_NAME"
NEW_HASH="$(sha256_of "$FIXTURES/download/$NEW_TAG/$BIN_NAME")"
printf '%s  %s\n' "$NEW_HASH" "$BIN_NAME" > "$FIXTURES/download/$NEW_TAG/$BIN_NAME.sha256"

cat > "$FIXTURES/download/$OLD_TAG/$BIN_NAME" <<'EOF'
#!/bin/sh
if [ "${1:-}" = "--check" ] && [ -f "${2:-}" ]; then
  exit 0
fi
printf 'fake-cinch-old\n'
EOF
chmod 755 "$FIXTURES/download/$OLD_TAG/$BIN_NAME"
OLD_HASH="$(sha256_of "$FIXTURES/download/$OLD_TAG/$BIN_NAME")"
printf '%s  %s\n' "$OLD_HASH" "$BIN_NAME" > "$FIXTURES/download/$OLD_TAG/$BIN_NAME.sha256"

# Corrupted checksum fixture
cp "$FIXTURES/download/$NEW_TAG/$BIN_NAME" "$FIXTURES/download/$BAD_TAG/$BIN_NAME"
printf '0000000000000000000000000000000000000000000000000000000000000000  %s\n' "$BIN_NAME" \
  > "$FIXTURES/download/$BAD_TAG/$BIN_NAME.sha256"

# Multi-line malformed checksum fixture
cp "$FIXTURES/download/$NEW_TAG/$BIN_NAME" "$FIXTURES/download/$MALFORMED_SHA_TAG/$BIN_NAME"
printf '%s  %s\n%s  %s\n' "$NEW_HASH" "$BIN_NAME" "$NEW_HASH" "$BIN_NAME" \
  > "$FIXTURES/download/$MALFORMED_SHA_TAG/$BIN_NAME.sha256"

# Mock GitHub releases API JSON:
# - Draft newer release (must skip)
# - Non-prerelease newer release (must skip)
# - Incomplete newer release missing .sha256 (must skip)
# - Complete older release
# - Complete newer release (must select!)
cat > "$FIXTURES/releases.json" <<EOF
[
  {
    "tag_name": "nightly-20261222-ffffffffffff-999",
    "draft": true,
    "prerelease": true,
    "published_at": "2026-12-22T01:00:00Z",
    "assets": [
      {"name": "$BIN_NAME"},
      {"name": "$BIN_NAME.sha256"}
    ]
  },
  {
    "tag_name": "nightly-20261221-eeeeeeeeeeee-888",
    "draft": false,
    "prerelease": false,
    "published_at": "2026-12-21T01:00:00Z",
    "assets": [
      {"name": "$BIN_NAME"},
      {"name": "$BIN_NAME.sha256"}
    ]
  },
  {
    "tag_name": "nightly-20261220-dddddddddddd-777",
    "draft": false,
    "prerelease": true,
    "published_at": "2026-12-20T01:00:00Z",
    "assets": [
      {"name": "$BIN_NAME"}
    ]
  },
  {
    "tag_name": "$OLD_TAG",
    "draft": false,
    "prerelease": true,
    "published_at": "2026-12-01T01:00:00Z",
    "assets": [
      {"name": "$BIN_NAME"},
      {"name": "$BIN_NAME.sha256"}
    ]
  },
  {
    "tag_name": "$NEW_TAG",
    "draft": false,
    "prerelease": true,
    "published_at": "2026-12-18T10:36:53Z",
    "assets": [
      {"name": "$BIN_NAME"},
      {"name": "$BIN_NAME.sha256"}
    ]
  }
]
EOF

API_URL="file://$FIXTURES/releases.json"
DL_BASE="file://$FIXTURES/download"

# 3. Verify non-HTTPS URLs are refused by default (without CINCH_ALLOW_INSECURE_URLS=1)
if CINCH_RELEASES_API_URL="$API_URL" \
   CINCH_DOWNLOAD_BASE_URL="$DL_BASE" \
   sh "$INSTALL_SH" --dir "$TMP_ROOT/refused" >/dev/null 2>&1; then
  fail "expected non-HTTPS URL to be rejected by default"
fi
if CINCH_DOWNLOAD_BASE_URL="http://example.com/releases/download" \
   sh "$INSTALL_SH" --dir "$TMP_ROOT/refused" --tag "$NEW_TAG" >/dev/null 2>&1; then
  fail "expected http:// download URL to be rejected by default"
fi
echo "PASS [non-HTTPS URLs rejected by default]"

# 4. Verify every available JSON parser selects NEW_TAG and installs cleanly
for parser in python3 jq awk; do
  if [ "$parser" != "awk" ] && ! command -v "$parser" >/dev/null 2>&1; then
    continue
  fi
  dest="$TMP_ROOT/install-$parser"
  out="$(CINCH_ALLOW_INSECURE_URLS=1 \
         CINCH_RELEASES_API_URL="$API_URL" \
         CINCH_DOWNLOAD_BASE_URL="$DL_BASE" \
         CINCH_INSTALL_PARSER="$parser" \
         sh "$INSTALL_SH" --dir "$dest" 2>&1)"
  printf '%s\n' "$out" | grep -q "installed cinch ($NEW_TAG)" \
    || fail "parser $parser did not install expected tag $NEW_TAG: $out"
  [ -x "$dest/cinch" ] || fail "parser $parser did not install executable $dest/cinch"
  [ "$("$dest/cinch")" = "fake-cinch-new" ] \
    || fail "parser $parser installed wrong binary payload"
  echo "PASS [parser=$parser]"
done

# 5. Verify --tag pins a specific release without touching the releases API
pinned_dest="$TMP_ROOT/install-pinned"
out="$(CINCH_ALLOW_INSECURE_URLS=1 \
       CINCH_RELEASES_API_URL="file://$TMP_ROOT/does-not-exist.json" \
       CINCH_DOWNLOAD_BASE_URL="$DL_BASE" \
       sh "$INSTALL_SH" --dir "$pinned_dest" --tag "$OLD_TAG" --no-modify-path 2>&1)"
printf '%s\n' "$out" | grep -q "installed cinch ($OLD_TAG)" \
  || fail "--tag did not install $OLD_TAG"
[ "$("$pinned_dest/cinch")" = "fake-cinch-old" ] \
  || fail "--tag installed wrong binary payload"
echo "PASS [--tag pinning + --no-modify-path]"

# 6. Verify --quiet suppresses normal output while still installing
quiet_dest="$TMP_ROOT/install-quiet"
quiet_out="$(CINCH_ALLOW_INSECURE_URLS=1 \
             CINCH_DOWNLOAD_BASE_URL="$DL_BASE" \
             sh "$INSTALL_SH" --quiet --dir "$quiet_dest" --tag "$NEW_TAG" 2>&1)"
[ -z "$quiet_out" ] || fail "--quiet produced unexpected output: $quiet_out"
[ "$("$quiet_dest/cinch")" = "fake-cinch-new" ] || fail "--quiet did not install binary"
echo "PASS [--quiet mode]"

# 7. Verify SHA-256 mismatch and malformed .sha256 fail without clobbering existing binary
for bad in "$BAD_TAG" "$MALFORMED_SHA_TAG"; do
  if CINCH_ALLOW_INSECURE_URLS=1 \
     CINCH_DOWNLOAD_BASE_URL="$DL_BASE" \
     sh "$INSTALL_SH" --dir "$pinned_dest" --tag "$bad" >/dev/null 2>&1; then
    fail "expected checksum validation failure for $bad"
  fi
  [ "$("$pinned_dest/cinch")" = "fake-cinch-old" ] \
    || fail "failed checksum install ($bad) clobbered existing binary"
done
echo "PASS [sha256 mismatch and malformed checksum rejected without clobbering]"

# 8. Verify unsafe tags and invalid --system are rejected
for bad_tag in ".." "." "-leading-dash" "foo/bar" "bad tag"; do
  if sh "$INSTALL_SH" --dir "$TMP_ROOT/bad" --tag "$bad_tag" >/dev/null 2>&1; then
    fail "expected unsafe tag '$bad_tag' to be rejected"
  fi
done
if sh "$INSTALL_SH" --system invalid-os >/dev/null 2>&1; then
  fail "expected invalid --system to fail"
fi
echo "PASS [unsafe tags and invalid --system rejected]"

# 9. Verify installing over an existing directory named `cinch` fails cleanly
dir_collision="$TMP_ROOT/dir-collision"
mkdir -p "$dir_collision/cinch"
if CINCH_ALLOW_INSECURE_URLS=1 \
   CINCH_DOWNLOAD_BASE_URL="$DL_BASE" \
   sh "$INSTALL_SH" --dir "$dir_collision" --tag "$NEW_TAG" >/dev/null 2>&1; then
  fail "expected directory collision at \$INSTALL_DIR/cinch to fail"
fi
echo "PASS [directory collision rejected]"

echo "All install.sh tests passed."
