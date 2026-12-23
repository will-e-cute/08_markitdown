#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUST_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-${HOME}/.cache/markitdown-linux-target}"
DIST_DIR="${RUST_DIR}/dist/linux"

cd "$RUST_DIR"

VERSION="$(grep -m1 -E '^version\s*=\s*"[^"]+"' Cargo.toml | sed -E 's/^version\s*=\s*"([^"]+)".*/\1/')"
if [[ -z "$VERSION" ]]; then
    echo "Impossible de déterminer la version depuis Cargo.toml" >&2
    exit 1
fi

echo "==> Version détectée : ${VERSION}"
echo "==> Répertoire de build Cargo : ${TARGET_DIR}"

echo "==> Exécution des tests..."
CARGO_TARGET_DIR="$TARGET_DIR" cargo test --workspace

echo "==> Vérification clippy..."
CARGO_TARGET_DIR="$TARGET_DIR" cargo clippy --workspace --all-targets -- -D warnings

echo "==> Compilation release..."
CARGO_TARGET_DIR="$TARGET_DIR" cargo build --workspace --release

CLI_BIN="${TARGET_DIR}/release/markitdown-cli"
GUI_BIN="${TARGET_DIR}/release/markitdown-gui"

if [[ ! -x "$CLI_BIN" || ! -x "$GUI_BIN" ]]; then
    echo "Binaires release introuvables dans ${TARGET_DIR}/release/" >&2
    exit 1
fi

STAGE_ROOT="$(mktemp -d)"
trap 'rm -rf "$STAGE_ROOT"' EXIT

DEB_NAME="markitdown-rust_${VERSION}_amd64.deb"
TAR_NAME="markitdown-rust-${VERSION}-linux-x86_64.tar.gz"
DEB_STAGE="${STAGE_ROOT}/deb"
TAR_DIR_NAME="markitdown-rust-${VERSION}-linux-x86_64"
TAR_STAGE="${STAGE_ROOT}/${TAR_DIR_NAME}"

# --- Staging .deb (sur système de fichiers Linux natif pour des permissions POSIX exactes) ---
mkdir -p \
    "${DEB_STAGE}/DEBIAN" \
    "${DEB_STAGE}/usr/bin" \
    "${DEB_STAGE}/usr/share/applications" \
    "${DEB_STAGE}/usr/share/icons/hicolor/scalable/apps" \
    "${DEB_STAGE}/usr/share/doc/markitdown-rust"

install -m 0755 "$CLI_BIN" "${DEB_STAGE}/usr/bin/markitdown-cli"
install -m 0755 "$GUI_BIN" "${DEB_STAGE}/usr/bin/markitdown-gui"
install -m 0644 "${SCRIPT_DIR}/markitdown-gui.desktop" "${DEB_STAGE}/usr/share/applications/markitdown-gui.desktop"
install -m 0644 "${SCRIPT_DIR}/markitdown-gui.svg" "${DEB_STAGE}/usr/share/icons/hicolor/scalable/apps/markitdown-gui.svg"
install -m 0644 "${RUST_DIR}/README.md" "${DEB_STAGE}/usr/share/doc/markitdown-rust/README.md"

cat > "${DEB_STAGE}/DEBIAN/control" <<EOF
Package: markitdown-rust
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Maintainer: MarkItDown Contributors <noreply@example.com>
Depends: libc6 (>= 2.35), libgcc-s1
Recommends: libwayland-client0, libx11-6, libxkbcommon0, libegl1 | libgl1, libfontconfig1, xdg-desktop-portal | zenity, xdg-utils
Suggests: tesseract-ocr, tesseract-ocr-fra, tesseract-ocr-eng
Description: MarkItDown GUI & CLI (Rust) - Convert documents to Markdown
 Fast native Rust GUI and CLI application to convert PDF, Office (DOCX, DOC,
 XLSX, XLS, PPTX, PPT), CSV, HTML, JSON, XML, EPUB, Jupyter Notebooks, ZIP,
 and images (metadata/EXIF or optional Tesseract OCR) to clean Markdown.
EOF
chmod 0644 "${DEB_STAGE}/DEBIAN/control"

cat > "${DEB_STAGE}/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 0755 "${DEB_STAGE}/DEBIAN/postinst"

cat > "${DEB_STAGE}/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 0755 "${DEB_STAGE}/DEBIAN/postrm"

dpkg-deb --build --root-owner-group "$DEB_STAGE" "${STAGE_ROOT}/${DEB_NAME}"

# --- Staging .tar.gz portable ---
mkdir -p "$TAR_STAGE"
install -m 0755 "$CLI_BIN" "${TAR_STAGE}/markitdown-cli"
install -m 0755 "$GUI_BIN" "${TAR_STAGE}/markitdown-gui"
install -m 0644 "${SCRIPT_DIR}/markitdown-gui.desktop" "${TAR_STAGE}/markitdown-gui.desktop"
install -m 0644 "${SCRIPT_DIR}/markitdown-gui.svg" "${TAR_STAGE}/markitdown-gui.svg"
install -m 0755 "${SCRIPT_DIR}/install.sh" "${TAR_STAGE}/install.sh"
install -m 0755 "${SCRIPT_DIR}/uninstall.sh" "${TAR_STAGE}/uninstall.sh"
install -m 0644 "${RUST_DIR}/README.md" "${TAR_STAGE}/README.md"

tar -C "$STAGE_ROOT" --owner=0 --group=0 -czf "${STAGE_ROOT}/${TAR_NAME}" "$TAR_DIR_NAME"

# --- Copie des artefacts et empreintes SHA-256 ---
mkdir -p "$DIST_DIR"
rm -f "${DIST_DIR}/${DEB_NAME}" "${DIST_DIR}/${TAR_NAME}" "${DIST_DIR}/SHA256SUMS.txt"
cp "${STAGE_ROOT}/${DEB_NAME}" "${DIST_DIR}/${DEB_NAME}"
cp "${STAGE_ROOT}/${TAR_NAME}" "${DIST_DIR}/${TAR_NAME}"

(
    cd "$DIST_DIR"
    sha256sum "$DEB_NAME" "$TAR_NAME" > SHA256SUMS.txt
)

echo ""
echo "==> Artefacts générés dans ${DIST_DIR} :"
ls -lh "$DIST_DIR"
echo ""
echo "==> Informations binaires :"
ls -lh "$CLI_BIN" "$GUI_BIN"
file "$CLI_BIN" "$GUI_BIN"
echo ""
echo "==> Dépendances dynamiques (cli) :"
ldd "$CLI_BIN"
echo "==> Dépendances dynamiques (gui) :"
ldd "$GUI_BIN"
if command -v objdump >/dev/null 2>&1; then
    echo "==> Version GLIBC maximale requise :"
    echo "  cli : $(objdump -T "$CLI_BIN" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -n 1 || echo 'none')"
    echo "  gui : $(objdump -T "$GUI_BIN" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -n 1 || echo 'none')"
fi
