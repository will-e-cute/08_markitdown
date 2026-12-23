#!/usr/bin/env bash
set -euo pipefail

SYSTEM_INSTALL=false

if [[ "${1:-}" == "--system" ]]; then
    SYSTEM_INSTALL=true
elif [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
    cat <<'USAGE'
Usage: ./uninstall.sh [--system]

Désinstalle MarkItDown GUI & CLI (Rust) installé via ./install.sh :
  (par défaut)  Désinstallation utilisateur (~/.local)
  --system      Désinstallation système (/usr/local, nécessite sudo)
USAGE
    exit 0
elif [[ $# -gt 0 ]]; then
    echo "Option inconnue : $1" >&2
    exit 1
fi

if [[ "$SYSTEM_INSTALL" == true ]]; then
    BIN_DIR="/usr/local/bin"
    APP_DIR="/usr/local/share/applications"
    ICON_DIR="/usr/local/share/icons/hicolor/scalable/apps"
else
    BIN_DIR="${HOME}/.local/bin"
    APP_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/applications"
    ICON_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/icons/hicolor/scalable/apps"
fi

rm -f \
    "${BIN_DIR}/markitdown-cli" \
    "${BIN_DIR}/markitdown-gui" \
    "${APP_DIR}/markitdown-gui.desktop" \
    "${ICON_DIR}/markitdown-gui.svg"

if command -v update-desktop-database >/dev/null 2>&1 && [[ -d "$APP_DIR" ]]; then
    update-desktop-database -q "$APP_DIR" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    ICON_ROOT="$(dirname "$(dirname "$ICON_DIR")")"
    [[ -d "$ICON_ROOT" ]] && gtk-update-icon-cache -q -t -f "$ICON_ROOT" || true
fi

echo "MarkItDown GUI & CLI désinstallé de ${BIN_DIR}."
