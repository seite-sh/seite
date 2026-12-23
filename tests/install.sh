#!/usr/bin/env bash
# Tests for install.sh — validates platform detection, checksum, and version logic
#
# Usage:
#   bash tests/install.sh
#
# These tests source individual functions from install.sh without running main().

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
INSTALL_SCRIPT="$PROJECT_DIR/install.sh"

PASSED=0
FAILED=0

pass() { PASSED=$((PASSED + 1)); echo "  PASS: $1"; }
fail() { FAILED=$((FAILED + 1)); echo "  FAIL: $1 — $2"; }

# Source install.sh without executing main()
export INSTALL_SH_SKIP_MAIN=1
# shellcheck source=../install.sh
. "$INSTALL_SCRIPT"

# Disable color output in tests (used by sourced install.sh functions)
export BOLD='' GREEN='' YELLOW='' RED='' RESET=''

echo "=== install.sh tests ==="
echo ""

# --- Platform detection ---
echo "Platform detection:"

detect_platform
OS_ACTUAL=$(uname -s)
ARCH_ACTUAL=$(uname -m)

case "$OS_ACTUAL" in
  Darwin) EXPECTED_OS="apple-darwin" ;;
  Linux)  EXPECTED_OS="unknown-linux-gnu" ;;
  *)      EXPECTED_OS="unsupported" ;;
esac

case "$ARCH_ACTUAL" in
  x86_64|amd64)  EXPECTED_ARCH="x86_64" ;;
  aarch64|arm64) EXPECTED_ARCH="aarch64" ;;
  *)             EXPECTED_ARCH="unsupported" ;;
esac

if [ "$OS_TRIPLE" = "$EXPECTED_OS" ]; then
  pass "OS detection: $OS_TRIPLE"
else
  fail "OS detection" "expected $EXPECTED_OS, got $OS_TRIPLE"
fi

if [ "$ARCH_TRIPLE" = "$EXPECTED_ARCH" ]; then
  pass "ARCH detection: $ARCH_TRIPLE"
else
  fail "ARCH detection" "expected $EXPECTED_ARCH, got $ARCH_TRIPLE"
fi

if [ "$TARGET" = "${EXPECTED_ARCH}-${EXPECTED_OS}" ]; then
  pass "TARGET triple: $TARGET"
else
  fail "TARGET triple" "expected ${EXPECTED_ARCH}-${EXPECTED_OS}, got $TARGET"
fi

echo ""

# --- Checksum verification ---
echo "Checksum verification:"

TMPFILE=$(mktemp)
echo "hello world" > "$TMPFILE"
EXPECTED_HASH="a948904f2f0f479b8f8197694b30184b0d2ed1c1cd2a1ec0fb85d299a192a447"
ACTUAL_HASH=$(compute_sha256 "$TMPFILE")

if [ "$ACTUAL_HASH" = "$EXPECTED_HASH" ]; then
  pass "SHA256 matches expected hash"
else
  fail "SHA256" "expected $EXPECTED_HASH, got $ACTUAL_HASH"
fi

# Verify same file gives same hash
ACTUAL_HASH2=$(compute_sha256 "$TMPFILE")
if [ "$ACTUAL_HASH" = "$ACTUAL_HASH2" ]; then
  pass "SHA256 is deterministic"
else
  fail "SHA256 determinism" "two runs gave different hashes"
fi

# Verify different content gives different hash
echo "different content" > "$TMPFILE"
ACTUAL_HASH3=$(compute_sha256 "$TMPFILE")
if [ "$ACTUAL_HASH" != "$ACTUAL_HASH3" ]; then
  pass "SHA256 differs for different content"
else
  fail "SHA256 collision" "different content gave same hash"
fi

rm -f "$TMPFILE"

echo ""

# --- Version resolution ---
echo "Version resolution:"

# Pinned version with v prefix (VERSION is read by resolve_version from install.sh)
export VERSION="v1.2.3"
RESOLVED=$(resolve_version 2>/dev/null)
if [ "$RESOLVED" = "v1.2.3" ]; then
  pass "Pinned version with v prefix: $RESOLVED"
else
  fail "Pinned version v prefix" "expected v1.2.3, got $RESOLVED"
fi

# Pinned version without v prefix
export VERSION="1.2.3"
RESOLVED=$(resolve_version 2>/dev/null)
if [ "$RESOLVED" = "v1.2.3" ]; then
  pass "Pinned version adds v prefix: $RESOLVED"
else
  fail "Pinned version auto-prefix" "expected v1.2.3, got $RESOLVED"
fi

unset VERSION

echo ""

# --- Install telemetry opt-out (mirrors src/telemetry.rs) ---
echo "Telemetry opt-out:"

check_telemetry() {
  # $1 = expected (send|skip), $2 = label, rest = VAR=value assignments
  _expected=$1; _label=$2; shift 2
  if (unset DO_NOT_TRACK SEITE_TELEMETRY CI; HOME=/nonexistent; for kv in "$@"; do export "${kv?}"; done; telemetry_allowed); then
    _got=send
  else
    _got=skip
  fi
  if [ "$_got" = "$_expected" ]; then
    pass "$_label: $_got"
  else
    fail "$_label" "expected $_expected, got $_got"
  fi
}

check_telemetry send "no opt-out"
check_telemetry skip "CI set" CI=true
check_telemetry skip "CI=1" CI=1
check_telemetry skip "DO_NOT_TRACK" DO_NOT_TRACK=1
check_telemetry skip "DO_NOT_TRACK beats SEITE_TELEMETRY=on" DO_NOT_TRACK=1 SEITE_TELEMETRY=on
check_telemetry skip "SEITE_TELEMETRY=0" SEITE_TELEMETRY=0
check_telemetry skip "SEITE_TELEMETRY=Disabled" SEITE_TELEMETRY=Disabled
check_telemetry send "SEITE_TELEMETRY=on beats CI" SEITE_TELEMETRY=on CI=true
check_telemetry skip "unknown SEITE_TELEMETRY falls through to CI" SEITE_TELEMETRY=maybe CI=1
check_telemetry send "blank CI" "CI= "
check_telemetry skip "SEITE_TELEMETRY=' off ' (ends trimmed)" "SEITE_TELEMETRY= off "
check_telemetry send "SEITE_TELEMETRY='o n' is unknown, like the CLI" "SEITE_TELEMETRY=o n"

# A saved `seite telemetry off` in ~/.seite/telemetry.json is honoured.
_tel_home=$(mktemp -d)
mkdir -p "$_tel_home/.seite"
printf '{\n  "enabled": false,\n  "notice_shown": true\n}' > "$_tel_home/.seite/telemetry.json"
check_telemetry skip "saved telemetry off" "HOME=$_tel_home"
check_telemetry send "SEITE_TELEMETRY=on beats saved off" "HOME=$_tel_home" SEITE_TELEMETRY=on
printf '{\n  "enabled": true,\n  "notice_shown": true\n}' > "$_tel_home/.seite/telemetry.json"
check_telemetry send "saved telemetry on" "HOME=$_tel_home"
rm -rf "$_tel_home"

# send_telemetry must not call curl when opted out
CURL_CALLED=0
# shellcheck disable=SC2329 # invoked by send_telemetry
curl() { CURL_CALLED=1; }
# shellcheck disable=SC2034 # read by send_telemetry
VERSION_TAG=v0.0.0 OS=test ARCH=test
CI=1 send_telemetry
if [ "$CURL_CALLED" = 0 ]; then
  pass "send_telemetry skips the request under CI"
else
  fail "send_telemetry under CI" "curl was called"
fi
CI=1 SEITE_TELEMETRY=on send_telemetry
if [ "$CURL_CALLED" = 1 ]; then
  pass "send_telemetry sends when SEITE_TELEMETRY=on (even under CI)"
else
  fail "send_telemetry with SEITE_TELEMETRY=on" "curl was not called"
fi
unset -f curl
unset CI SEITE_TELEMETRY

echo ""

# --- Summary ---
# --- Whole install, against a local release directory ---
echo "End-to-end install:"

E2E=$(mktemp -d)
RELEASE="$E2E/release/v9.9.9"
ARCHIVE="seite-${ARCH_TRIPLE}-${OS_TRIPLE}.tar.gz"
mkdir -p "$RELEASE"
printf '#!/bin/sh\necho "seite 9.9.9"\n' > "$E2E/seite"
tar czf "$RELEASE/$ARCHIVE" -C "$E2E" seite
SUM=$(compute_sha256 "$RELEASE/$ARCHIVE")

# run_install <dir name>: install into $E2E/<dir name>; the script runs in
# its own shell, as `curl ... | sh` does.
run_install() {
  env -u INSTALL_SH_SKIP_MAIN VERSION=9.9.9 INSTALL_DIR="$E2E/$1" \
    DOWNLOAD_BASE="file://$E2E/release" DO_NOT_TRACK=1 sh < "$INSTALL_SCRIPT" >/dev/null 2>&1
}

echo "$SUM  $ARCHIVE" > "$RELEASE/checksums-sha256.txt"
if run_install good && [ "$("$E2E/good/seite")" = "seite 9.9.9" ]; then
  pass "installs a runnable binary"
else
  fail "install" "no runnable binary in INSTALL_DIR"
fi

echo "$(printf '%064d' 0)  $ARCHIVE" > "$RELEASE/checksums-sha256.txt"
if run_install tampered || [ -e "$E2E/tampered/seite" ]; then
  fail "wrong checksum" "installed anyway"
else
  pass "refuses a wrong checksum"
fi

echo "$SUM  another-file.tar.gz" > "$RELEASE/checksums-sha256.txt"
if run_install unlisted || [ -e "$E2E/unlisted/seite" ]; then
  fail "missing checksum" "installed anyway"
else
  pass "refuses an archive without a checksum"
fi
rm -rf "$E2E"

echo ""

echo "=== Results: $PASSED passed, $FAILED failed ==="

if [ "$FAILED" -gt 0 ]; then
  exit 1
fi
