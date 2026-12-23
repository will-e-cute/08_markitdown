#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SYSTEM_INSTALL=false

if [[ "${1:-}" == "--system" ]]; then
    SYSTEM_INSTALL=true
elif [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
    cat <<'USAGE'
Usage: ./install.sh [--system]

Installe MarkItDown GUI & CLI (Rust) sur Linux :
  (par défaut)  Installation utilisateur dans ~/.local/bin et ~/.local/share (sans sudo)
  --system      Installation système dans /usr/local/bin et /usr/local/share (nécessite sudo)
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

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

install -m 0755 "${SCRIPT_DIR}/markitdown-cli" "${BIN_DIR}/markitdown-cli"
install -m 0755 "${SCRIPT_DIR}/markitdown-gui" "${BIN_DIR}/markitdown-gui"
install -m 0644 "${SCRIPT_DIR}/markitdown-gui.svg" "${ICON_DIR}/markitdown-gui.svg"

sed "s|^Exec=.*|Exec=${BIN_DIR}/markitdown-gui|" \
    "${SCRIPT_DIR}/markitdown-gui.desktop" > "${APP_DIR}/markitdown-gui.desktop"
chmod 0644 "${APP_DIR}/markitdown-gui.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q "$APP_DIR" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    ICON_ROOT="$(dirname "$(dirname "$ICON_DIR")")"
    gtk-update-icon-cache -q -t -f "$ICON_ROOT" || true
fi

echo "MarkItDown GUI & CLI installé dans ${BIN_DIR}."
echo "Raccourci bureau : ${APP_DIR}/markitdown-gui.desktop"
if [[ "$SYSTEM_INSTALL" == false ]] && [[ ":${PATH}:" != *":${BIN_DIR}:"* ]]; then
    echo "Note : ajoutez '${BIN_DIR}' à votre variable PATH pour lancer 'markitdown-cli' directement."
fi
