use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use eframe::egui;
use markitdown_core::{run_batch_conversion, ConversionEvent, ConversionOptions};

pub enum ProgressAction {
    None,
    OpenPreview(Vec<PathBuf>),
    Finished(Vec<PathBuf>),
}

pub struct ProgressModal {
    pub open: bool,
    pub is_converting: bool,
    pub was_cancelled: bool,
    cancel_flag: Arc<AtomicBool>,
    rx: Option<Receiver<ConversionEvent>>,
    worker_handle: Option<JoinHandle<()>>,
    progress: f32,
    status_text: String,
    logs: Vec<String>,
    output_dir: Option<PathBuf>,
    pub converted_files: Vec<PathBuf>,
    copied_at: Option<Instant>,
    error_summary: Option<String>,
}

impl Default for ProgressModal {
    fn default() -> Self {
        Self {
            open: false,
            is_converting: false,
            was_cancelled: false,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            rx: None,
            worker_handle: None,
            progress: 0.0,
            status_text: "Préparation...".to_string(),
            logs: Vec::new(),
            output_dir: None,
            converted_files: Vec::new(),
            copied_at: None,
            error_summary: None,
        }
    }
}

impl ProgressModal {
    pub fn start(&mut self, options: ConversionOptions) {
        self.join_worker();

        self.open = true;
        self.is_converting = true;
        self.was_cancelled = false;
        self.progress = 0.0;
        self.status_text = "Scan des fichiers à convertir...".to_string();
        self.logs.clear();
        self.output_dir = Some(options.output_dir.clone());
        self.converted_files.clear();
        self.copied_at = None;
        self.error_summary = None;

        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Arc::clone(&cancel_flag);

        let (tx, rx) = crossbeam_channel::unbounded();
        self.rx = Some(rx);

        self.worker_handle = Some(std::thread::spawn(move || {
            let _ = run_batch_conversion(&options, &cancel_flag, Some(&tx));
        }));
    }

    pub fn cancel(&mut self) {
        if self.is_converting {
            self.cancel_flag.store(true, Ordering::Relaxed);
            self.status_text = "Annulation en cours...".to_string();
        }
    }

    pub fn join_worker(&mut self) {
        if let Some(handle) = self.worker_handle.take() {
            let _ = handle.join();
        }
    }

    /// Poll worker events without blocking. Returns newly finished file list if batch just completed.
    pub fn poll(&mut self) -> Option<Vec<PathBuf>> {
        let mut finished_files = None;

        if let Some(rx) = &self.rx {
            while let Ok(event) = rx.try_recv() {
                match event {
                    ConversionEvent::Started { total } => {
                        self.status_text = format!("Conversion de {total} fichier(s)...");
                    }
                    ConversionEvent::Progress {
                        processed,
                        total,
                        current_file,
                    } => {
                        self.progress = if total > 0 {
                            processed as f32 / total as f32
                        } else {
                            1.0
                        };
                        self.status_text = format!("Traitement : {current_file}");
                    }
                    ConversionEvent::FileCompleted {
                        file_path,
                        success,
                        message,
                        ..
                    } => {
                        let icon = if success { "✓" } else { "✗" };
                        let fname = file_path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("fichier");
                        self.logs.push(format!("{icon} {fname}: {message}"));
                    }
                    ConversionEvent::Finished {
                        success_count,
                        total,
                        created_files,
                    } => {
                        self.is_converting = false;
                        self.progress = 1.0;
                        self.converted_files = created_files.clone();
                        if total == 0 {
                            self.status_text =
                                "Aucun fichier compatible trouvé à convertir.".to_string();
                        } else {
                            self.status_text = format!(
                                "Terminé : {success_count}/{total} fichier(s) traité(s) avec succès."
                            );
                            if success_count < total {
                                let failures = total - success_count;
                                self.error_summary = Some(format!(
                                    "{success_count}/{total} fichier(s) traité(s) ({failures} échec(s)). Consultez le journal ci-dessous."
                                ));
                            }
                        }
                        finished_files = Some(created_files);
                    }
                    ConversionEvent::Cancelled {
                        success_count,
                        total,
                        created_files,
                    } => {
                        self.is_converting = false;
                        self.was_cancelled = true;
                        self.converted_files = created_files.clone();
                        self.status_text = format!(
                            "Conversion annulée : {success_count}/{total} fichier(s) converti(s) avant l'arrêt."
                        );
                        self.logs
                            .push("\n⚠ Conversion interrompue par l'utilisateur.".to_string());
                        finished_files = Some(created_files);
                    }
                }
            }
        }

        if finished_files.is_some() {
            self.rx = None;
            self.join_worker();
        }

        finished_files
    }

    pub fn show(&mut self, ctx: &egui::Context) -> ProgressAction {
        let mut action = ProgressAction::None;

        if let Some(files) = self.poll() {
            action = ProgressAction::Finished(files);
        }

        if self.is_converting {
            ctx.request_repaint_after(Duration::from_millis(80));
        }

        if !self.open {
            return action;
        }

        let mut close_clicked = false;
        let mut cancel_clicked = false;
        let mut preview_clicked = false;

        egui::Window::new("Conversion en cours...")
            .collapsible(false)
            .resizable(true)
            .default_size([620.0, 400.0])
            .min_size([460.0, 280.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let pct = (self.progress * 100.0).round() as u32;
                ui.add(
                    egui::ProgressBar::new(self.progress)
                        .show_percentage()
                        .animate(self.is_converting)
                        .text(format!("{pct} %")),
                );
                ui.add_space(4.0);
                ui.label(&self.status_text);

                if let Some(err_summary) = &self.error_summary {
                    ui.add_space(4.0);
                    ui.colored_label(egui::Color32::from_rgb(198, 40, 40), err_summary);
                }

                ui.add_space(6.0);

                // Log area
                let log_height = (ui.available_height() - 42.0).max(120.0);
                let log_text = self.logs.join("\n");
                egui::ScrollArea::vertical()
                    .id_salt("progress_log_scroll")
                    .max_height(log_height)
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut readonly = log_text.as_str();
                        ui.add_sized(
                            [ui.available_width(), log_height],
                            egui::TextEdit::multiline(&mut readonly)
                                .font(egui::TextStyle::Monospace),
                        );
                    });

                ui.separator();

                ui.horizontal(|ui| {
                    let recently_copied = self
                        .copied_at
                        .map(|t| t.elapsed() < Duration::from_secs(2))
                        .unwrap_or(false);
                    if recently_copied {
                        ctx.request_repaint_after(Duration::from_millis(250));
                    }
                    let copy_label = if recently_copied {
                        "✓ Journal copié !"
                    } else {
                        "📋 Copier le journal"
                    };

                    if ui.button(copy_label).clicked() {
                        ctx.copy_text(log_text);
                        self.copied_at = Some(Instant::now());
                    }

                    let can_open_dir = !self.is_converting
                        && self
                            .output_dir
                            .as_ref()
                            .map(|p| p.exists())
                            .unwrap_or(false);
                    if ui
                        .add_enabled(can_open_dir, egui::Button::new("📂 Ouvrir le dossier"))
                        .clicked()
                    {
                        if let Some(dir) = &self.output_dir {
                            let _ = open::that(dir);
                        }
                    }

                    let can_preview = !self.converted_files.is_empty();
                    if ui
                        .add_enabled(can_preview, egui::Button::new("👁 Aperçu Markdown"))
                        .clicked()
                    {
                        preview_clicked = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.is_converting {
                            let cancelling = self.cancel_flag.load(Ordering::Relaxed);
                            if ui
                                .add_enabled(!cancelling, egui::Button::new("Annuler"))
                                .clicked()
                            {
                                cancel_clicked = true;
                            }
                        } else if ui.button("Fermer").clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });

        if cancel_clicked {
            self.cancel();
        }
        if preview_clicked {
            action = ProgressAction::OpenPreview(self.converted_files.clone());
        }
        if close_clicked {
            self.open = false;
        }

        action
    }
}
