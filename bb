#!/usr/bin/env bash
# Bloody Board (BB).
#   ./bb           same as "./bb open"
#   ./bb open      start the server in the background if needed, and open the GPU-accelerated window
#   ./bb stop      stop the background server
#   ./bb launcher  add Bloody Board to the desktop app launcher
#   ./bb start     build if needed and run in this terminal   http://127.0.0.1:8195
#   ./bb dev       run backend + Vite live reload             http://127.0.0.1:5174
#   ./bb build     build Blood server and web UI
#   ./bb check     run Blood tests/check/lint and web lint/types/tests
#   ./bb mcp       run stdio MCP server for agents
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

BLOOD_BIN="${BLOOD_BIN:-$HOME/.local/blood/blood}"
SERVER_BIN="$ROOT/blood/target/bb-server"

build_server() {
  mkdir -p "$ROOT/blood/target"
  (cd "$ROOT/blood/server" && "$BLOOD_BIN" build -o "$SERVER_BIN")
}

build_web() {
  [ -d "$ROOT/web/node_modules" ] || (cd "$ROOT/web" && npm ci --silent)
  (cd "$ROOT/web" && npm run --silent build)
}

ensure_built() {
  if [ ! -x "$SERVER_BIN" ] || [ -n "$(find "$ROOT/blood/core" "$ROOT/blood/server" -name '*.blood' -newer "$SERVER_BIN" -print -quit 2>/dev/null)" ]; then
    build_server
  fi
  if [ ! -f "$ROOT/web/dist/index.html" ] || [ -n "$(find "$ROOT/web/src" "$ROOT/web/index.html" "$ROOT/web/package.json" -newer "$ROOT/web/dist/index.html" -print -quit 2>/dev/null)" ]; then
    build_web
  fi
}

case "${1:-open}" in
  build)
    build_server
    build_web
    ;;
  start)
    ensure_built
    export BB_DATA="${BB_DATA:-$ROOT/data}"
    export BB_WEB="${BB_WEB:-$ROOT/web/dist}"
    export BB_PORT="${BB_PORT:-8195}"
    exec "$SERVER_BIN" serve
    ;;
  open)
    url="http://127.0.0.1:${BB_PORT:-8195}"
    up() { curl -sf -o /dev/null -m 2 "$url/api/health"; }
    if ! up; then
      systemctl --user reset-failed bloody-board 2>/dev/null || true
      extra_env=()
      for v in BB_DATA BB_WEB BB_PORT BLOOD_BIN; do
        [ -n "${!v:-}" ] && extra_env+=("--setenv=$v=${!v}")
      done
      systemd-run --user --quiet --collect --unit=bloody-board --setenv=PATH="$PATH" "${extra_env[@]}" \
        --property=KillMode=mixed --property=TimeoutStopSec=10 "$ROOT/bb" start
      for _ in $(seq 80); do up && break; sleep 0.2; done
      up || { notify-send "Bloody Board did not start" "See: journalctl --user -u bloody-board"; exit 1; }
    fi

    ui_gpu="${BB_UI_GPU:-}"
    gpu_file="${BB_DATA:-$ROOT/data}/gpu.json"
    if [ -z "$ui_gpu" ] && [ -f "$gpu_file" ]; then
      ui_gpu="$(sed -n 's/.*"ui_gpu"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$gpu_file" | head -n1)"
    fi
    if [ "${ui_gpu:-intel}" != "default" ] &&
      command -v chromium >/dev/null &&
      [ -e /sys/bus/pci/devices/0000:00:02.0 ] &&
      [ -f /usr/share/glvnd/egl_vendor.d/50_mesa.json ] &&
      [ -f /usr/share/vulkan/icd.d/intel_icd.json ]; then
      profile_dir="${BB_DATA:-$ROOT/data}/ui-profile"
      mkdir -p "$profile_dir"
      touch "$profile_dir/First Run"
      setsid -f env __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json \
        VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/intel_icd.json \
        MESA_LOADER_DRIVER_OVERRIDE=iris \
        DRI_PRIME=pci-0000_00_02_0 \
        chromium --user-data-dir="$profile_dir" \
        --no-first-run --no-default-browser-check --disable-extensions --disable-sync \
        --class=bloody-board --app="$url" </dev/null >/dev/null 2>&1
      exit 0
    fi
    if command -v omarchy-launch-webapp >/dev/null; then exec omarchy-launch-webapp "$url"; fi
    exec xdg-open "$url"
    ;;
  stop)
    systemctl --user stop bloody-board
    ;;
  launcher)
    entry="${XDG_DATA_HOME:-$HOME/.local/share}/applications/bloody-board.desktop"
    printf '%s\n' "[Desktop Entry]" "Type=Application" "Name=Bloody Board" \
      "Comment=Contract-first task board powered by Blood and bsqlite" "Exec=\"$ROOT/bb\" open" \
      "Categories=Development;" "Terminal=false" >"$entry"
    echo "Added $entry"
    ;;
  dev)
    build_server
    export BB_DATA="${BB_DATA:-$ROOT/data}"
    export BB_WEB="${BB_WEB:-$ROOT/web/dist}"
    export BB_PORT="${BB_PORT:-8195}"
    trap 'kill 0' EXIT INT TERM
    "$SERVER_BIN" serve &
    (cd "$ROOT/web" && npm run dev) &
    wait
    ;;
  mcp)
    ensure_built >/dev/null
    export BB_DATA="${BB_DATA:-$ROOT/data}"
    exec "$SERVER_BIN" mcp
    ;;
  check)
    (cd "$ROOT/blood" && "$BLOOD_BIN" test && "$BLOOD_BIN" check && "$BLOOD_BIN" lint)
    (cd "$ROOT/web" && npm run lint && npm run types && npm test)
    ;;
  bench)
    ensure_built
    shift
    exec node "$ROOT/bench/bench.mjs" "${1:-5000}" "${2:-10}"
    ;;
  storybook)
    [ -d "$ROOT/web/node_modules" ] || (cd "$ROOT/web" && npm ci --silent)
    cd "$ROOT/web" && exec npm run storybook
    ;;
  *)
    echo "Usage: ./bb [open|start|stop|dev|build|check|mcp|launcher]" >&2
    exit 2
    ;;
esac
