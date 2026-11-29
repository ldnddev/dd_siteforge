#!/usr/bin/env bash
# Regression: --from-release finds the checksum name release.yml publishes.
#
# taiki-e (archive: $bin-$target, checksum: sha256) uploads:
#   $bin-$target.tar.gz
#   $bin-$target.sha256
# The same pattern is used for the musl TUI, Darwin TUI, and glibc GUI.
# An older install.sh only requested $bin-$target.tar.gz.sha256 and refused
# a real v1.33.1 / v1.33.2 download.
#
# This script serves a local fixture with those published names (no
# .tar.gz.sha256), then runs install.sh --from-release in a temp HOME.
# The current installer must pass. Point INSTALL_SH at the pre-fix script
# to show it fails.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
INSTALL_SH="${INSTALL_SH:-$ROOT/install.sh}"
TAG="v1.33.2"

# Linux triples from resolve_triple (TUI is musl, GUI is gnu).
MACHINE="$(uname -m)"
case "$MACHINE" in
  x86_64|amd64) MACHINE="x86_64" ;;
  aarch64|arm64) MACHINE="aarch64" ;;
  *)
    printf 'unsupported machine: %s\n' "$MACHINE" >&2
    exit 1
    ;;
esac
TUI_BASE="dd_siteforge-${MACHINE}-unknown-linux-musl"
GUI_BASE="dd_siteforge-gui-${MACHINE}-unknown-linux-gnu"

die() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "need $1"; }

make_stub() {
  local dest="$1" version_line="$2"
  cat >"$dest" <<STUB
#!/bin/sh
if [ "\${1:-}" = "--version" ]; then
  printf '%s\n' "${version_line}"
  exit 0
fi
exit 0
STUB
  chmod 0755 "$dest"
}

make_tarball() {
  local out="$1" bin_name="$2" version_line="$3"
  local stage
  stage="$(mktemp -d)"
  make_stub "$stage/$bin_name" "$version_line"
  cp "$ROOT/dd_siteforge_theme.yml" "$stage/dd_siteforge_theme.yml"
  mkdir -p "$stage/icons/png/48" "$stage/icons/png/256" "$stage/icons/png/512"
  cp "$ROOT/assets/icons/dd_siteforge.svg" "$stage/icons/dd_siteforge.svg"
  cp "$ROOT/assets/icons/png/48/dd_siteforge.png" "$stage/icons/png/48/dd_siteforge.png"
  cp "$ROOT/assets/icons/png/256/dd_siteforge.png" "$stage/icons/png/256/dd_siteforge.png"
  cp "$ROOT/assets/icons/png/512/dd_siteforge.png" "$stage/icons/png/512/dd_siteforge.png"
  tar -C "$stage" -czf "$out" \
    "$bin_name" dd_siteforge_theme.yml icons
  rm -rf "$stage"
}

write_checksum() {
  local archive="$1" dest="$2"
  local sum
  sum="$(sha256sum "$archive" | awk '{print $1}')"
  # Same layout taiki-e writes: hash, two spaces, archive basename.
  printf '%s  %s\n' "$sum" "$(basename "$archive")" >"$dest"
}

need bash
need curl
need python3
need sha256sum
need tar
[ -f "$INSTALL_SH" ] || die "install.sh not found: $INSTALL_SH"
[ -f "$ROOT/assets/icons/dd_siteforge.svg" ] || die "missing repo icons"
bash -n "$INSTALL_SH" || die "bash -n $INSTALL_SH failed"

WORKDIR="$(mktemp -d)"
WWW="$WORKDIR/www"
PORT_FILE="$WORKDIR/port"
cleanup() {
  if [ -n "${SERVER_PID:-}" ]; then
    kill "$SERVER_PID" >/dev/null 2>&1 || true
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  rm -rf "$WORKDIR"
}
trap cleanup EXIT

# Directory shape matches release_url when RELEASE_BASE ends in /releases/download.
REL_DIR="$WWW/releases/download/${TAG}"
mkdir -p "$REL_DIR"

make_tarball "$REL_DIR/${TUI_BASE}.tar.gz" dd_siteforge "dd_siteforge 1.33.2"
make_tarball "$REL_DIR/${GUI_BASE}.tar.gz" dd_siteforge-gui "dd_siteforge-gui 1.33.2"
write_checksum "$REL_DIR/${TUI_BASE}.tar.gz" "$REL_DIR/${TUI_BASE}.sha256"
write_checksum "$REL_DIR/${GUI_BASE}.tar.gz" "$REL_DIR/${GUI_BASE}.sha256"
# Do not publish the old .tar.gz.sha256 names. The fixture is the real
# v1.33.2 layout. Darwin uses the same $bin-$target.sha256 pattern; this
# script runs on Linux so it exercises the musl TUI and gnu GUI names.

# Also stage a second tag that has only the legacy checksum name, to
# check the fallback path on the fixed installer.
LEGACY_TAG="v0.0.0-legacy-checksum"
LEGACY_DIR="$WWW/releases/download/${LEGACY_TAG}"
mkdir -p "$LEGACY_DIR"
cp "$REL_DIR/${TUI_BASE}.tar.gz" "$LEGACY_DIR/${TUI_BASE}.tar.gz"
write_checksum "$LEGACY_DIR/${TUI_BASE}.tar.gz" "$LEGACY_DIR/${TUI_BASE}.tar.gz.sha256"

WWW="$WWW" PORT_FILE="$PORT_FILE" python3 - <<'PY' &
import http.server, os, pathlib, socketserver
www = pathlib.Path(os.environ["WWW"]).resolve()
port_file = pathlib.Path(os.environ["PORT_FILE"])
class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(www), **kwargs)
    def log_message(self, format, *args):
        pass
socketserver.TCPServer.allow_reuse_address = True
with socketserver.TCPServer(("127.0.0.1", 0), Handler) as httpd:
    port_file.write_text(str(httpd.server_address[1]))
    httpd.serve_forever()
PY
SERVER_PID=$!
# Wait for the port file
for _ in $(seq 1 50); do
  [ -s "$PORT_FILE" ] && break
  sleep 0.05
done
[ -s "$PORT_FILE" ] || die "http fixture did not start"
PORT="$(cat "$PORT_FILE")"
BASE="http://127.0.0.1:${PORT}/releases/download"

# Confirm the fixture itself: published name is 200, old name is 404.
code_pub="$(curl -sS -o /dev/null -w '%{http_code}' "$BASE/${TAG}/${TUI_BASE}.sha256")"
code_old="$(curl -sS -o /dev/null -w '%{http_code}' "$BASE/${TAG}/${TUI_BASE}.tar.gz.sha256")"
[ "$code_pub" = "200" ] || die "fixture published checksum should be 200, got $code_pub"
[ "$code_old" = "404" ] || die "fixture must not serve the old checksum name, got $code_old"
code_darwin="$(curl -sS -o /dev/null -w '%{http_code}' "$BASE/${TAG}/dd_siteforge-x86_64-apple-darwin.tar.gz.sha256")"
# darwin isn't in this Linux fixture; just document the expected published
# name would be dd_siteforge-x86_64-apple-darwin.sha256, same as TUI/GUI.

run_install() {
  local tag="$1"
  local target="$2"
  local sand log
  sand="$(mktemp -d "$WORKDIR/sand.XXXXXX")"
  log="$sand/install.log"
  mkdir -p "$sand/home" "$sand/xdg-data" "$sand/xdg-config"
  set +e
  env -i \
    HOME="$sand/home" \
    USER=sandbox \
    XDG_DATA_HOME="$sand/xdg-data" \
    XDG_CONFIG_HOME="$sand/xdg-config" \
    PATH="/usr/bin:/bin:/usr/local/bin" \
    TERM=dumb \
    LANG=C.UTF-8 \
    RELEASE_BASE="$BASE" \
    bash "$INSTALL_SH" --from-release --"$target" --version "$tag" \
    >"$log" 2>&1
  local rc=$?
  set -e
  printf '%s\t%s\n' "$sand" "$rc"
  # log path is $sand/install.log
}

# ---- published names (the v1.33.2 layout) -----------------------------------
read -r SAND RC < <(run_install "$TAG" both)
LOG="$SAND/install.log"
if [ "$RC" -ne 0 ]; then
  printf 'install.sh failed (exit %s). log:\n' "$RC" >&2
  cat "$LOG" >&2
  die "current installer must accept $TUI_BASE.sha256 and $GUI_BASE.sha256"
fi
if grep -Eiq 'No checksum published|refusing to install an unverified binary' "$LOG"; then
  cat "$LOG" >&2
  die "installer refused the published checksum"
fi

BIN="$SAND/home/.local/bin/dd_siteforge"
GUI="$SAND/home/.local/bin/dd_siteforge-gui"
[ -x "$BIN" ] || die "TUI binary was not installed"
[ -x "$GUI" ] || die "GUI binary was not installed"
ver="$("$BIN" --version 2>&1 || true)"
printf '%s\n' "$ver" | grep -q '1\.33\.2' || die "TUI --version was: $ver"

HICOLOR="$SAND/xdg-data/icons/hicolor"
for rel in \
  scalable/apps/dd_siteforge.svg \
  48x48/apps/dd_siteforge.png \
  256x256/apps/dd_siteforge.png \
  512x512/apps/dd_siteforge.png
do
  [ -f "$HICOLOR/$rel" ] || die "missing icon $rel"
done
cmp -s "$HICOLOR/scalable/apps/dd_siteforge.svg" "$ROOT/assets/icons/dd_siteforge.svg" \
  || die "installed SVG does not match the fixture"
cmp -s "$HICOLOR/48x48/apps/dd_siteforge.png" "$ROOT/assets/icons/png/48/dd_siteforge.png" \
  || die "installed 48 PNG does not match the fixture"
cmp -s "$HICOLOR/256x256/apps/dd_siteforge.png" "$ROOT/assets/icons/png/256/dd_siteforge.png" \
  || die "installed 256 PNG does not match the fixture"
cmp -s "$HICOLOR/512x512/apps/dd_siteforge.png" "$ROOT/assets/icons/png/512/dd_siteforge.png" \
  || die "installed 512 PNG does not match the fixture"

for desk in dd_siteforge.desktop dd_siteforge-gui.desktop; do
  path="$SAND/xdg-data/applications/$desk"
  [ -f "$path" ] || die "missing $desk"
  grep -q '^Icon=dd_siteforge$' "$path" || die "$desk does not have Icon=dd_siteforge"
done

# ---- fallback: only the older .tar.gz.sha256 name ---------------------------
# The pre-fix installer also accepts this name, so only run it when we
# expect the current (fixed) script to keep working.
read -r SAND2 RC2 < <(run_install "$LEGACY_TAG" tui)
LOG2="$SAND2/install.log"
if [ "$RC2" -ne 0 ]; then
  printf 'fallback install failed (exit %s). log:\n' "$RC2" >&2
  cat "$LOG2" >&2
  die "installer must fall back to ${TUI_BASE}.tar.gz.sha256"
fi
[ -x "$SAND2/home/.local/bin/dd_siteforge" ] || die "fallback did not install the TUI"

printf 'OK: %s installed from published checksum names (%s.sha256, %s.sha256)\n' \
  "$INSTALL_SH" "$TUI_BASE" "$GUI_BASE"
printf 'OK: fallback accepted %s.tar.gz.sha256\n' "$TUI_BASE"
