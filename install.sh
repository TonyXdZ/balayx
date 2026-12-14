#!/bin/sh
# Installs both programs and adds Balayx to the applications menu.
set -e
cd "$(dirname "$0")"
cargo install --path .
mkdir -p "$HOME/.local/share/applications"
for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 "assets/icon-$size.png" \
        "$HOME/.local/share/icons/hicolor/${size}x${size}/apps/balayx.png"
done
cat > "$HOME/.local/share/applications/balayx.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Balayx
Comment=See what fills your disk and clean it
Exec="$HOME/.cargo/bin/balayx-gui"
Icon=$HOME/.local/share/icons/hicolor/256x256/apps/balayx.png
Terminal=false
Categories=Utility;System;
StartupWMClass=balayx
DESKTOP
echo "Done. Open 'Balayx' from your applications, or run: balayx-gui"
