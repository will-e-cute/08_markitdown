use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use crossbeam_channel::Sender;
use rayon::prelude::*;

use crate::conflict::{ConflictPolicy, OutputPathAllocator};
use crate::converters::convert_file;
use crate::ocr::check_ocr_availability;
use crate::scanner::{scan_files_to_convert, ScannedFile};

#[derive(Debug, Clone)]
pub struct ConversionOptions {
    pub input_paths: Vec<PathBuf>,
    pub output_dir: PathBuf,
    pub recursive: bool,
    pub preserve_structure: bool,
    pub use_ocr: bool,
    pub ocr_lang: Option<String>,
    pub custom_tesseract_cmd: Option<PathBuf>,
    pub conflict_policy: ConflictPolicy,
    pub parallel: bool,
}

impl Default for ConversionOptions {
    fn default() -> Self {
        Self {
            input_paths: Vec::new(),
            output_dir: PathBuf::from("output"),
            recursive: true,
            preserve_structure: false,
            use_ocr: false,
            ocr_lang: None,
            custom_tesseract_cmd: None,
            conflict_policy: ConflictPolicy::Rename,
            parallel: true,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ConversionEvent {
    Started {
        total: usize,
    },
    Progress {
        processed: usize,
        total: usize,
        current_file: String,
    },
    FileCompleted {
        file_path: PathBuf,
        output_path: Option<PathBuf>,
        success: bool,
        skipped: bool,
        message: String,
    },
    Cancelled {
        success_count: usize,
        total: usize,
        created_files: Vec<PathBuf>,
    },
    Finished {
        success_count: usize,
        total: usize,
        created_files: Vec<PathBuf>,
    },
}

#[derive(Debug, Clone)]
pub struct BatchResult {
    pub success_count: usize,
    pub total: usize,
    pub cancelled: bool,
    pub created_files: Vec<PathBuf>,
}

fn emit(tx: Option<&Sender<ConversionEvent>>, event: ConversionEvent) {
    if let Some(sender) = tx {
        let _ = sender.send(event);
    }
}

pub fn run_batch_conversion(
    options: &ConversionOptions,
    cancel_flag: &AtomicBool,
    event_tx: Option<&Sender<ConversionEvent>>,
) -> BatchResult {
    let entries = scan_files_to_convert(&options.input_paths, options.recursive);
    let total = entries.len();

    if total == 0 {
        emit(
            event_tx,
            ConversionEvent::Finished {
                success_count: 0,
                total: 0,
                created_files: Vec::new(),
            },
        );
        return BatchResult {
            success_count: 0,
            total: 0,
            cancelled: false,
            created_files: Vec::new(),
        };
    }

    if cancel_flag.load(Ordering::Relaxed) {
        emit(
            event_tx,
            ConversionEvent::Cancelled {
                success_count: 0,
                total,
                created_files: Vec::new(),
            },
        );
        return BatchResult {
            success_count: 0,
            total,
            cancelled: true,
            created_files: Vec::new(),
        };
    }

    emit(event_tx, ConversionEvent::Started { total });

    let _ = std::fs::create_dir_all(&options.output_dir);

    let cached_ocr = options
        .use_ocr
        .then(|| check_ocr_availability(options.custom_tesseract_cmd.as_deref()));

    let allocator = OutputPathAllocator::new();
    let processed_count = AtomicUsize::new(0);
    let success_count = AtomicUsize::new(0);
    let created_files: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    let process_entry = |entry: &ScannedFile| {
        if cancel_flag.load(Ordering::Relaxed) {
            return;
        }

        let current_name = entry
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("fichier")
            .to_string();

        let target_dir = if options.preserve_structure {
            match &entry.rel_subfolder {
                Some(rel) if !rel.as_os_str().is_empty() => options.output_dir.join(rel),
                _ => options.output_dir.clone(),
            }
        } else {
            options.output_dir.clone()
        };

        let stem = entry
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("document");

        match allocator.allocate(&target_dir, stem, options.conflict_policy) {
            Ok(None) => {
                success_count.fetch_add(1, Ordering::Relaxed);
                let done = processed_count.fetch_add(1, Ordering::Relaxed) + 1;
                emit(
                    event_tx,
                    ConversionEvent::FileCompleted {
                        file_path: entry.path.clone(),
                        output_path: None,
                        success: true,
                        skipped: true,
                        message: format!("Ignoré (existe déjà): {stem}.md"),
                    },
                );
                emit(
                    event_tx,
                    ConversionEvent::Progress {
                        processed: done,
                        total,
                        current_file: current_name,
                    },
                );
            }
            Ok(Some(out_path)) => {
                let result = convert_file(
                    &entry.path,
                    options.use_ocr,
                    options.ocr_lang.as_deref(),
                    options.custom_tesseract_cmd.as_deref(),
                    cached_ocr.as_ref(),
                );

                match result {
                    Ok(markdown) => match std::fs::write(&out_path, markdown.as_bytes()) {
                        Ok(()) => {
                            let out_name = out_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("output.md")
                                .to_string();
                            created_files
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .push(out_path.clone());
                            success_count.fetch_add(1, Ordering::Relaxed);
                            let done = processed_count.fetch_add(1, Ordering::Relaxed) + 1;
                            emit(
                                event_tx,
                                ConversionEvent::FileCompleted {
                                    file_path: entry.path.clone(),
                                    output_path: Some(out_path),
                                    success: true,
                                    skipped: false,
                                    message: format!("Converti: {out_name}"),
                                },
                            );
                            emit(
                                event_tx,
                                ConversionEvent::Progress {
                                    processed: done,
                                    total,
                                    current_file: current_name,
                                },
                            );
                        }
                        Err(err) => {
                            let done = processed_count.fetch_add(1, Ordering::Relaxed) + 1;
                            emit(
                                event_tx,
                                ConversionEvent::FileCompleted {
                                    file_path: entry.path.clone(),
                                    output_path: None,
                                    success: false,
                                    skipped: false,
                                    message: format!("Erreur: {err}"),
                                },
                            );
                            emit(
                                event_tx,
                                ConversionEvent::Progress {
                                    processed: done,
                                    total,
                                    current_file: current_name,
                                },
                            );
                        }
                    },
                    Err(err) => {
                        let done = processed_count.fetch_add(1, Ordering::Relaxed) + 1;
                        emit(
                            event_tx,
                            ConversionEvent::FileCompleted {
                                file_path: entry.path.clone(),
                                output_path: None,
                                success: false,
                                skipped: false,
                                message: format!("Erreur: {err}"),
                            },
                        );
                        emit(
                            event_tx,
                            ConversionEvent::Progress {
                                processed: done,
                                total,
                                current_file: current_name,
                            },
                        );
                    }
                }
            }
            Err(err) => {
                let done = processed_count.fetch_add(1, Ordering::Relaxed) + 1;
                emit(
                    event_tx,
                    ConversionEvent::FileCompleted {
                        file_path: entry.path.clone(),
                        output_path: None,
                        success: false,
                        skipped: false,
                        message: format!("Erreur: {err}"),
                    },
                );
                emit(
                    event_tx,
                    ConversionEvent::Progress {
                        processed: done,
                        total,
                        current_file: current_name,
                    },
                );
            }
        }
    };

    if options.parallel && total > 1 {
        entries.par_iter().for_each(process_entry);
    } else {
        entries.iter().for_each(process_entry);
    }

    let final_success = success_count.load(Ordering::Relaxed);
    let final_files = created_files
        .into_inner()
        .unwrap_or_else(|p| p.into_inner());
    let was_cancelled = cancel_flag.load(Ordering::Relaxed);

    if was_cancelled {
        emit(
            event_tx,
            ConversionEvent::Cancelled {
                success_count: final_success,
                total,
                created_files: final_files.clone(),
            },
        );
    } else {
        emit(
            event_tx,
            ConversionEvent::Finished {
                success_count: final_success,
                total,
                created_files: final_files.clone(),
            },
        );
    }

    BatchResult {
        success_count: final_success,
        total,
        cancelled: was_cancelled,
        created_files: final_files,
    }
}
