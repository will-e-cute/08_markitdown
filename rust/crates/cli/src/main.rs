use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use clap::Parser;
use directories::UserDirs;
use markitdown_core::{
    check_ocr_availability, run_batch_conversion, scan_files_to_convert, ConflictPolicy,
    ConversionEvent, ConversionOptions,
};

fn default_output_dir() -> PathBuf {
    if let Some(user_dirs) = UserDirs::new() {
        if let Some(docs) = user_dirs.document_dir() {
            return docs.join("Markitdown");
        }
        return user_dirs.home_dir().join("Documents").join("Markitdown");
    }
    PathBuf::from("output")
}

#[derive(Debug, Parser)]
#[command(
    name = "markitdown-cli",
    version,
    about = "MarkItDown CLI (Rust) - Convertir des documents (PDF, Word, Excel, PowerPoint, Web, Images OCR...) en Markdown."
)]
struct Cli {
    /// Chemins vers les fichiers ou dossiers à convertir.
    #[arg(required = true)]
    inputs: Vec<PathBuf>,

    /// Dossier de destination pour les fichiers Markdown générés.
    #[arg(short, long, default_value_os_t = default_output_dir())]
    output: PathBuf,

    /// Désactive la recherche récursive dans les sous-dossiers.
    #[arg(long)]
    no_recursive: bool,

    /// Reproduit l'arborescence des dossiers source dans le dossier de sortie.
    #[arg(long)]
    preserve_structure: bool,

    /// Active l'OCR pour les images via Tesseract.
    #[arg(long)]
    ocr: bool,

    /// Langues pour Tesseract (ex: 'fra', 'eng', 'fra+eng').
    #[arg(long)]
    ocr_lang: Option<String>,

    /// Chemin personnalisé vers l'exécutable Tesseract (ex: /usr/bin/tesseract ou tesseract.exe).
    #[arg(long)]
    tesseract_cmd: Option<PathBuf>,

    /// Écrase les fichiers Markdown existants au lieu de les renommer (_1, _2...).
    #[arg(long, conflicts_with = "skip_existing")]
    overwrite: bool,

    /// Ignore la conversion si le fichier Markdown cible existe déjà.
    #[arg(long, conflicts_with = "overwrite")]
    skip_existing: bool,

    /// Désactive la conversion parallèle (traite les fichiers un par un).
    #[arg(long)]
    sequential: bool,
}

fn main() -> ExitCode {
    let args = Cli::parse();

    let output_dir = match std::fs::create_dir_all(&args.output) {
        Ok(()) => dunce::canonicalize(&args.output).unwrap_or_else(|_| args.output.clone()),
        Err(err) => {
            eprintln!(
                "ERREUR: Impossible de créer le dossier de destination '{}': {err}",
                args.output.display()
            );
            return ExitCode::FAILURE;
        }
    };

    let recursive = !args.no_recursive;
    let conflict_policy = if args.overwrite {
        ConflictPolicy::Overwrite
    } else if args.skip_existing {
        ConflictPolicy::Skip
    } else {
        ConflictPolicy::Rename
    };

    println!(
        "Scanning files in {} source path(s)...",
        args.inputs.len()
    );
    let preview_entries = scan_files_to_convert(&args.inputs, recursive);
    if preview_entries.is_empty() {
        println!("Aucun fichier compatible trouvé.");
        return ExitCode::SUCCESS;
    }

    println!(
        "{} fichier(s) détecté(s). Début de la conversion vers: {}\n",
        preview_entries.len(),
        output_dir.display()
    );

    let mut use_ocr = args.ocr;
    if use_ocr {
        let ocr_status = check_ocr_availability(args.tesseract_cmd.as_deref());
        if !ocr_status.available {
            println!(
                "ATTENTION: {}. L'OCR sera ignoré.",
                ocr_status.message
            );
            use_ocr = false;
        } else {
            println!("OCR activé: {}", ocr_status.message);
        }
    }

    let options = ConversionOptions {
        input_paths: args.inputs,
        output_dir,
        recursive,
        preserve_structure: args.preserve_structure,
        use_ocr,
        ocr_lang: args.ocr_lang,
        custom_tesseract_cmd: args.tesseract_cmd,
        conflict_policy,
        parallel: !args.sequential,
    };

    let cancel_flag = AtomicBool::new(false);
    let (tx, rx) = crossbeam_channel::unbounded();

    let printer = std::thread::spawn(move || {
        let mut total = 0usize;
        let mut idx = 0usize;
        while let Ok(event) = rx.recv() {
            match event {
                ConversionEvent::Started { total: t } => {
                    total = t;
                }
                ConversionEvent::FileCompleted {
                    file_path,
                    success,
                    skipped,
                    message,
                    ..
                } => {
                    idx += 1;
                    let fname = file_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("fichier");
                    if skipped {
                        println!("[{idx}/{total}] {fname}: {message}");
                    } else if success {
                        println!("[{idx}/{total}] {fname}: OK ({message})");
                    } else {
                        println!("[{idx}/{total}] {fname}: ERREUR ({message})");
                    }
                }
                ConversionEvent::Progress { .. }
                | ConversionEvent::Finished { .. }
                | ConversionEvent::Cancelled { .. } => {}
            }
        }
    });

    let result = run_batch_conversion(&options, &cancel_flag, Some(&tx));
    drop(tx);
    let _ = printer.join();

    println!(
        "\nTerminé: {}/{} fichier(s) traité(s) avec succès.",
        result.success_count, result.total
    );

    if result.success_count == result.total && !result.cancelled {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
