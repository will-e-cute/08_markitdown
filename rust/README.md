# MarkItDown GUI & CLI (Rust)

Implémentation **100 % Rust** de l'application MarkItDown GUI & CLI (workspace Cargo indépendant de la version Python de référence).

## Architecture

```text
rust/
├── Cargo.toml                 # Workspace Cargo
├── linux/                     # Assets et scripts de packaging Linux (Ubuntu 24.04++)
│   ├── build-linux.sh         # Build release + génération .deb et .tar.gz + SHA256SUMS
│   ├── install.sh             # Installation utilisateur ou --system depuis l'archive portable
│   ├── uninstall.sh           # Désinstallation depuis l'archive portable
│   ├── markitdown-gui.desktop # Raccourci FreeDesktop (Wayland/X11)
│   └── markitdown-gui.svg     # Icône vectorielle de l'application
└── crates/
    ├── core/                  # markitdown-core : moteur de conversion sans dépendance GUI
    │   └── src/
    │       ├── formats.rs     # Extensions supportées (hors Outlook .msg et Audio)
    │       ├── scanner.rs     # Scan O(N) avec canonicalisation multiplateforme (dunce)
    │       ├── conflict.rs    # Politiques Rename / Overwrite / Skip (thread-safe)
    │       ├── ocr.rs         # Détection & appel CLI Tesseract (Linux & Windows)
    │       ├── engine.rs      # Orchestration batch parallèle (rayon + AtomicBool + channel)
    │       └── converters/    # PDF (unpdf), Office (undoc), HTML (htmd), CSV, IPYNB, EPUB, ZIP, Images
    ├── cli/                   # markitdown-cli : binaire console (clap)
    └── gui/                   # markitdown-gui : interface graphique native (eframe / egui)
```

## Formats supportés

- **Documents** : `.pdf`, `.docx`, `.doc`, `.pptx`, `.ppt`
- **Tableurs & données** : `.xlsx`, `.xls`, `.csv`, `.json`, `.xml`
- **Web & texte** : `.html`, `.htm`, `.xhtml`, `.txt`, `.text`, `.ipynb`, `.epub`, `.zip`
- **Images** : `.jpg`, `.jpeg`, `.png`, `.bmp`, `.gif`, `.tiff`, `.webp` (métadonnées/EXIF ou OCR Tesseract)

> **Hors périmètre** : les emails Outlook (`.msg`) et les fichiers audio (`.mp3`, `.wav`) ne sont volontairement pas pris en charge dans la version Rust.

## Compilation & Tests

Depuis le dossier `rust/` :

```bash
# Exécuter toute la suite de tests
cargo test --workspace

# Vérifications statiques
cargo clippy --workspace --all-targets

# Compiler les binaires (debug)
cargo build --workspace

# Compiler en mode optimisé (release)
cargo build --workspace --release
```

Les exécutables générés se trouvent dans `rust/target/release/` :
- **Windows** : `markitdown-cli.exe` et `markitdown-gui.exe` (sans fenêtre console en build release)
- **Linux** : `markitdown-cli` et `markitdown-gui`

## Distribution & Installation Linux (Ubuntu 24.04++)

Les paquets prêts à distribuer sont générés dans `rust/dist/linux/` :
- `markitdown-rust_0.1.0_amd64.deb` (paquet Debian/Ubuntu recommandé)
- `markitdown-rust-0.1.0-linux-x86_64.tar.gz` (archive portable autonome)
- `SHA256SUMS.txt` (empreintes de vérification)

### 1. Installer via le paquet `.deb` (Ubuntu 24.04 / 24.10 / 25.04+)

```bash
sudo apt install ./markitdown-rust_0.1.0_amd64.deb
```

Le paquet installe :
- `/usr/bin/markitdown-cli`
- `/usr/bin/markitdown-gui`
- Le lanceur bureau `MarkItDown` (`/usr/share/applications/markitdown-gui.desktop`) et son icône SVG.

### 2. Installer via l'archive portable `.tar.gz`

```bash
tar -xzf markitdown-rust-0.1.0-linux-x86_64.tar.gz
cd markitdown-rust-0.1.0-linux-x86_64

# Installation utilisateur (sans sudo, dans ~/.local/bin et ~/.local/share)
./install.sh

# Ou installation système (dans /usr/local/bin et /usr/local/share)
sudo ./install.sh --system
```

Pour désinstaller : `./uninstall.sh` (ou `sudo ./uninstall.sh --system`).

### 3. Activer l'OCR sur Ubuntu (optionnel)

```bash
sudo apt install tesseract-ocr tesseract-ocr-fra tesseract-ocr-eng
```

### 4. Compiler et packager nativement sous Linux

```bash
sudo apt install build-essential pkg-config
cd rust
bash linux/build-linux.sh
```

> Les binaires Linux sont compilés en release (avec LTO thin et strip des symboles) et ne lient dynamiquement que les bibliothèques système standard (`libc.so.6`, `libm.so.6`, `libgcc_s.so.1`) avec compatibilité `GLIBC >= 2.35`, ce qui couvre Ubuntu 24.04 (GLIBC 2.39) et versions ultérieures.

## Utilisation CLI

```bash
# Convertir un fichier
./target/release/markitdown-cli document.pdf -o ./output

# Convertir un dossier récursivement en conservant l'arborescence
./target/release/markitdown-cli ./documents -o ./output --preserve-structure

# Activer l'OCR
./target/release/markitdown-cli scan.png -o ./output --ocr --ocr-lang fra+eng

# Politique de conflit
./target/release/markitdown-cli ./documents -o ./output --overwrite
./target/release/markitdown-cli ./documents -o ./output --skip-existing

# Exécution séquentielle (désactiver le parallélisme)
./target/release/markitdown-cli ./documents -o ./output --sequential
```

## Utilisation GUI

```bash
./target/release/markitdown-gui
```

Fonctionnalités incluses :
- Glisser-déposer de fichiers et dossiers avec surbrillance visuelle
- Liste multi-sélection (Ctrl/Shift + clic, touche `Suppr`)
- Conservation de l'arborescence et choix de la politique de conflit
- Détection/configuration de Tesseract-OCR et sélection des langues
- Dialogue de progression en temps réel avec annulation propre et journal copiable
- Visionneuse Markdown intégrée (onglet rendu visuel `egui_commonmark` + onglet code source brut)
- Persistance automatique des réglages et de la taille de fenêtre (`settings.toml`)
