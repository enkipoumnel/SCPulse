#!/usr/bin/env bash
set -euo pipefail

echo "Building SCPulse (release) for Linux..."
cargo build --release -p scpulse-app

INSTALL_BIN="${HOME}/.local/bin/scpulse"
DESKTOP_DIR="${HOME}/.local/share/applications"

mkdir -p "$(dirname "${INSTALL_BIN}")" "${DESKTOP_DIR}"
install -m 755 target/release/scpulse "${INSTALL_BIN}"
sed "s|^Exec=scpulse gui$|Exec=${INSTALL_BIN} gui|" linux/scpulse.desktop > "${DESKTOP_DIR}/scpulse.desktop"

echo "Installed SCPulse to ${INSTALL_BIN}"
echo "Desktop entry installed to ${DESKTOP_DIR}/scpulse.desktop"
