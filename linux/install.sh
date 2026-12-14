#!/usr/bin/env bash
set -euo pipefail

echo "Building SCPulse (release) for Linux..."
cargo build --release -p scpulse-app

INSTALL_BIN="${HOME}/.local/bin/scpulse"
DESKTOP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/256x256/apps"

mkdir -p "$(dirname "${INSTALL_BIN}")" "${DESKTOP_DIR}" "${ICON_DIR}"
install -m 755 target/release/scpulse "${INSTALL_BIN}"
install -m 644 assets/scpulse-icon.png "${ICON_DIR}/scpulse.png"
sed "s|^Exec=scpulse gui$|Exec=${INSTALL_BIN} gui|" linux/scpulse.desktop > "${DESKTOP_DIR}/scpulse.desktop"

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed SCPulse to ${INSTALL_BIN}"
echo "Icon installed to ${ICON_DIR}/scpulse.png"
echo "Desktop entry installed to ${DESKTOP_DIR}/scpulse.desktop"
