#!/bin/sh
# Removes the programs, the menu entry and the icons.
cargo uninstall balayx
rm -f "$HOME/.local/share/applications/balayx.desktop"
for size in 16 24 32 48 64 128 256 512; do
    rm -f "$HOME/.local/share/icons/hicolor/${size}x${size}/apps/balayx.png"
done
echo "Balayx removed."
