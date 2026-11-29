#!/usr/bin/env bash
set -e
rm -f "$HOME/.local/bin/skl-launcher" \
      "$HOME/.local/bin/skl-launcher-uninstall" \
      "$HOME/.local/share/applications/skl-launcher.desktop" \
      "$HOME/.local/share/icons/hicolor/256x256/apps/skl-launcher.png"
rm -rf "$HOME/.local/share/skl-launcher"

read -r -p "Also delete game data (~/.skl-launcher)? [y/N] " ans
case "$ans" in
  [yY]*) rm -rf "$HOME/.skl-launcher" ;;
esac
echo "SKL Launcher uninstalled."
