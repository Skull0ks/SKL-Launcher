#!/usr/bin/env bash
# Установщик SKL Launcher для Linux (Rust)
set -e
HERE="$(cd "$(dirname "$0")" && pwd)"
APP_DIR="$HOME/.local/share/skl-launcher"
BIN_DIR="$HOME/.local/bin"
APPS_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"

echo "=== Installing SKL Launcher ==="

BIN_SRC=""
if [ -f "$HERE/skl-launcher" ]; then
  BIN_SRC="$HERE/skl-launcher"
elif [ -f "$HERE/target/release/skl-launcher" ]; then
  BIN_SRC="$HERE/target/release/skl-launcher"
elif command -v cargo >/dev/null 2>&1 && [ -f "$HERE/Cargo.toml" ]; then
  echo "Building release binary with cargo..."
  (cd "$HERE" && cargo build --release)
  BIN_SRC="$HERE/target/release/skl-launcher"
else
  echo "ERROR: skl-launcher binary not found and cargo is not available."
  exit 1
fi

mkdir -p "$APP_DIR" "$BIN_DIR" "$APPS_DIR" "$ICON_DIR"
cp "$BIN_SRC" "$BIN_DIR/skl-launcher"
chmod +x "$BIN_DIR/skl-launcher"

if [ -f "$HERE/skl-launcher.png" ]; then
  cp "$HERE/skl-launcher.png" "$ICON_DIR/skl-launcher.png"
fi

cat > "$APPS_DIR/skl-launcher.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=SKL Launcher
Comment=Minimalist Minecraft Launcher
Exec=$BIN_DIR/skl-launcher
Icon=skl-launcher
Terminal=false
Categories=Game;
StartupWMClass=skl-launcher
EOF

if [ -f "$HERE/uninstall.sh" ]; then
  cp "$HERE/uninstall.sh" "$BIN_DIR/skl-launcher-uninstall"
  chmod +x "$BIN_DIR/skl-launcher-uninstall"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
fi

echo "Done! Run: skl-launcher"
