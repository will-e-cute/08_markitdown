use std::collections::HashSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use markitdown_core::{
    check_ocr_availability, ConflictPolicy, ConversionOptions, OcrStatus, SUPPORTED_EXTENSIONS,
};

use crate::markdown_viewer::MarkdownViewerModal;
use crate::progress_modal::{ProgressAction, ProgressModal};
use crate::settings::{default_output_dir, AppSettings};

fn canonical_key(path: &Path) -> PathBuf {
    let resolved = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    {
        PathBuf::from(resolved.to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        resolved
    }
}

pub struct MarkItDownApp {
    settings: AppSettings,
    input_paths: Vec<PathBuf>,
    input_keys: HashSet<PathBuf>,
    selected_indices: HashSet<usize>,
    last_clicked_index: Option<usize>,
    output_dir_text: String,
    ocr_status: OcrStatus,
    status_text: String,
    last_converted_files: Vec<PathBuf>,
    progress_modal: ProgressModal,
    viewer_modal: MarkdownViewerModal,
    tesseract_dialog_open: bool,
    tesseract_dialog_text: String,
    confirm_close_open: bool,
    allow_close_now: bool,
    error_banner: Option<String>,
}

impl MarkItDownApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, mut settings: AppSettings) -> Self {
        if !settings.output_dir.exists() {
            let fallback = default_output_dir();
            if settings.output_dir.as_os_str().is_empty() {
                settings.output_dir = fallback;
            }
            let _ = std::fs::create_dir_all(&settings.output_dir);
        }

        let custom_cmd = if settings.custom_tesseract_path.trim().is_empty() {
            None
        } else {
            Some(Path::new(settings.custom_tesseract_path.trim()))
        };
        let ocr_status = check_ocr_availability(custom_cmd);

        if !ocr_status.available {
            settings.use_ocr = false;
        }

        let output_dir_text = settings.output_dir.display().to_string();

        Self {
            settings,
            input_paths: Vec::new(),
            input_keys: HashSet::new(),
            selected_indices: HashSet::new(),
            last_clicked_index: None,
            output_dir_text,
            ocr_status,
            status_text: "Prêt".to_string(),
            last_converted_files: Vec::new(),
            progress_modal: ProgressModal::default(),
            viewer_modal: MarkdownViewerModal::default(),
            tesseract_dialog_open: false,
            tesseract_dialog_text: String::new(),
            confirm_close_open: false,
            allow_close_now: false,
            error_banner: None,
        }
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            if !p.exists() {
                continue;
            }
            let key = canonical_key(&p);
            if self.input_keys.insert(key) {
                self.input_paths.push(p);
            }
        }
    }

    fn remove_selected(&mut self) {
        if self.selected_indices.is_empty() {
            return;
        }
        let mut to_remove: Vec<usize> = self.selected_indices.drain().collect();
        to_remove.sort_unstable_by(|a, b| b.cmp(a));
        for idx in to_remove {
            if idx < self.input_paths.len() {
                let removed = self.input_paths.remove(idx);
                self.input_keys.remove(&canonical_key(&removed));
            }
        }
        self.last_clicked_index = None;
    }

    fn clear_list(&mut self) {
        self.input_paths.clear();
        self.input_keys.clear();
        self.selected_indices.clear();
        self.last_clicked_index = None;
    }

    fn refresh_ocr_status(&mut self) {
        let trimmed = self.settings.custom_tesseract_path.trim().to_string();
        let custom_cmd = if trimmed.is_empty() {
            None
        } else {
            Some(Path::new(trimmed.as_str()))
        };
        self.ocr_status = check_ocr_availability(custom_cmd);
        if !self.ocr_status.available {
            self.settings.use_ocr = false;
        }
    }

    fn save_current_settings(&mut self, ctx: &egui::Context) {
        let trimmed_out = self.output_dir_text.trim();
        if !trimmed_out.is_empty() {
            self.settings.output_dir = PathBuf::from(trimmed_out);
        }
        if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
            let size = rect.size();
            if size.x >= 400.0 && size.y >= 300.0 {
                self.settings.window_size = [size.x, size.y];
            }
        }
        self.settings.save();
    }

    fn start_conversion(&mut self, ctx: &egui::Context) {
        if self.input_paths.is_empty() {
            self.error_banner =
                Some("Veuillez sélectionner au moins un fichier ou dossier à convertir.".to_string());
            return;
        }

        let output_dir = PathBuf::from(self.output_dir_text.trim());
        if output_dir.as_os_str().is_empty() {
            self.error_banner = Some("Veuillez choisir un dossier de destination valide.".to_string());
            return;
        }
        if let Err(err) = std::fs::create_dir_all(&output_dir) {
            self.error_banner = Some(format!(
                "Impossible d'accéder au dossier de destination : {err}"
            ));
            return;
        }

        self.error_banner = None;
        self.settings.output_dir = output_dir.clone();
        self.save_current_settings(ctx);
        self.status_text = "Conversion en cours...".to_string();

        let custom_tesseract_cmd = {
            let t = self.settings.custom_tesseract_path.trim();
            if t.is_empty() {
                None
            } else {
                Some(PathBuf::from(t))
            }
        };

        let options = ConversionOptions {
            input_paths: self.input_paths.clone(),
            output_dir,
            recursive: self.settings.recursive,
            preserve_structure: self.settings.preserve_structure,
            use_ocr: self.settings.use_ocr && self.ocr_status.available,
            ocr_lang: self.settings.ocr_lang.clone(),
            custom_tesseract_cmd,
            conflict_policy: self.settings.conflict_policy,
            parallel: true,
        };

        self.progress_modal.start(options);
    }

    fn handle_drop_and_keys(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped.is_empty() {
            let paths: Vec<PathBuf> = dropped.into_iter().map(|f| f.path().to_path_buf()).collect();
            self.add_paths(paths);
        }

        if !self.progress_modal.open
            && !self.viewer_modal.open
            && !self.tesseract_dialog_open
            && !ctx.egui_wants_keyboard_input()
        {
            let delete_pressed = ctx.input(|i| {
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)
            });
            if delete_pressed {
                self.remove_selected();
            }
        }
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if self.allow_close_now {
            return;
        }
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested {
            if self.progress_modal.is_converting {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm_close_open = true;
            } else {
                self.save_current_settings(ctx);
            }
        }
    }

    fn draw_tesseract_dialog(&mut self, ctx: &egui::Context) {
        if !self.tesseract_dialog_open {
            return;
        }

        let mut keep_open = self.tesseract_dialog_open;
        let mut accepted = false;
        let mut cancelled = false;

        egui::Window::new("Configuration de Tesseract-OCR")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .min_width(500.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                #[cfg(windows)]
                let label_text = "Chemin complet vers l'exécutable tesseract.exe (laisser vide pour la détection automatique) :";
                #[cfg(not(windows))]
                let label_text = "Chemin complet vers l'exécutable tesseract (ex: /usr/bin/tesseract, laisser vide pour la détection automatique) :";
                ui.label(label_text);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tesseract_dialog_text)
                            .desired_width(300.0),
                    );
                    if ui.button("Parcourir...").clicked() {
                        #[cfg(windows)]
                        let dialog = rfd::FileDialog::new()
                            .set_title("Sélectionner tesseract.exe")
                            .add_filter("Exécutable", &["exe"]);
                        #[cfg(not(windows))]
                        let dialog = rfd::FileDialog::new()
                            .set_title("Sélectionner l'exécutable tesseract");
                        if let Some(path) = dialog.pick_file() {
                            self.tesseract_dialog_text = path.display().to_string();
                        }
                    }
                    if ui.button("Détection auto").clicked() {
                        self.tesseract_dialog_text.clear();
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Annuler").clicked() {
                            cancelled = true;
                        }
                        if ui.button("OK").clicked() {
                            accepted = true;
                        }
                    });
                });
            });

        if accepted {
            self.settings.custom_tesseract_path = self.tesseract_dialog_text.trim().to_string();
            self.refresh_ocr_status();
            self.settings.save();
            self.tesseract_dialog_open = false;
        } else if cancelled || !keep_open {
            self.tesseract_dialog_open = false;
        }
    }

    fn draw_confirm_close_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_close_open {
            return;
        }

        let mut confirm_yes = false;
        let mut confirm_no = false;

        egui::Window::new("Quitter pendant la conversion ?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    "Une conversion est en cours d'exécution. Voulez-vous l'annuler et quitter ?",
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Non").clicked() {
                            confirm_no = true;
                        }
                        if ui.button("Oui, quitter").clicked() {
                            confirm_yes = true;
                        }
                    });
                });
            });

        if confirm_yes {
            self.progress_modal.cancel();
            self.progress_modal.join_worker();
            self.save_current_settings(ctx);
            self.confirm_close_open = false;
            self.allow_close_now = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if confirm_no {
            self.confirm_close_open = false;
        }
    }

    fn draw_drag_overlay(&self, ctx: &egui::Context) {
        let is_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if !is_hovering {
            return;
        }

        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("drag_drop_overlay"),
        ));
        let screen_rect = ctx.content_rect();
        painter.rect_filled(
            screen_rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 120, 212, 40),
        );
        painter.rect_stroke(
            screen_rect.shrink(8.0),
            6.0,
            egui::Stroke::new(2.5, egui::Color32::from_rgb(0, 120, 212)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            screen_rect.center(),
            egui::Align2::CENTER_CENTER,
            "Déposez vos fichiers ou dossiers ici",
            egui::FontId::proportional(22.0),
            egui::Color32::from_rgb(0, 90, 170),
        );
    }
}

impl eframe::App for MarkItDownApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        self.handle_drop_and_keys(&ctx);
        self.handle_close_request(&ctx);

        egui::CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);

            // Title
            ui.heading("MarkItDown - Convertisseur universel (Rust)");
            ui.separator();

            if let Some(err) = self.error_banner.clone() {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(255, 235, 238))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.colored_label(egui::Color32::from_rgb(183, 28, 28), &err);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("✕").clicked() {
                                        self.error_banner = None;
                                    }
                                },
                            );
                        });
                    });
            }

            // Input group
            ui.group(|ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    egui::RichText::new(
                        "Documents et dossiers à convertir (Glisser-déposer supporté)",
                    )
                    .strong(),
                );

                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_sized([155.0, 30.0], egui::Button::new("📄 Ajouter des fichiers..."))
                        .clicked()
                    {
                        if let Some(files) = rfd::FileDialog::new()
                            .set_title("Sélectionner un ou plusieurs fichiers à convertir")
                            .add_filter("Tous documents compatibles", SUPPORTED_EXTENSIONS)
                            .add_filter("Tous les fichiers", &["*"])
                            .pick_files()
                        {
                            self.add_paths(files);
                        }
                    }

                    if ui
                        .add_sized([145.0, 30.0], egui::Button::new("📁 Ajouter un dossier..."))
                        .clicked()
                    {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_title("Sélectionner un dossier à convertir")
                            .pick_folder()
                        {
                            self.add_paths(vec![folder]);
                        }
                    }

                    if ui
                        .add_enabled(
                            !self.selected_indices.is_empty(),
                            egui::Button::new("➖ Retirer la sélection")
                                .min_size(egui::vec2(140.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.remove_selected();
                    }

                    if ui
                        .add_enabled(
                            !self.input_paths.is_empty(),
                            egui::Button::new("🗑 Vider la liste")
                                .min_size(egui::vec2(110.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.clear_list();
                    }
                });

                egui::Frame::canvas(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("input_list_scroll")
                        .min_scrolled_height(120.0)
                        .max_height(180.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if self.input_paths.is_empty() {
                                ui.add_space(36.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new(
                                            "Aucun élément sélectionné. Glissez-déposez vos fichiers ici.",
                                        )
                                        .color(egui::Color32::GRAY),
                                    );
                                });
                            } else {
                                let modifiers = ui.input(|i| i.modifiers);
                                for (idx, path) in self.input_paths.iter().enumerate() {
                                    let prefix = if path.is_dir() {
                                        "📁 [Dossier] "
                                    } else {
                                        "📄 [Fichier] "
                                    };
                                    let label = format!("{prefix}{}", path.display());
                                    let is_selected = self.selected_indices.contains(&idx);
                                    if ui.selectable_label(is_selected, label).clicked() {
                                        if modifiers.ctrl || modifiers.command {
                                            if !self.selected_indices.remove(&idx) {
                                                self.selected_indices.insert(idx);
                                            }
                                        } else if modifiers.shift {
                                            if let Some(last) = self.last_clicked_index {
                                                let (start, end) = if last <= idx {
                                                    (last, idx)
                                                } else {
                                                    (idx, last)
                                                };
                                                for k in start..=end {
                                                    self.selected_indices.insert(k);
                                                }
                                            } else {
                                                self.selected_indices.insert(idx);
                                            }
                                        } else {
                                            self.selected_indices.clear();
                                            self.selected_indices.insert(idx);
                                        }
                                        self.last_clicked_index = Some(idx);
                                    }
                                }
                            }
                        });
                });

                let count_text = match self.input_paths.len() {
                    0 => "Aucun élément sélectionné. Glissez-déposez vos fichiers ici.".to_string(),
                    1 => {
                        let name = self.input_paths[0]
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("");
                        format!("1 élément sélectionné : {name}")
                    }
                    n => format!("{n} éléments sélectionnés."),
                };
                ui.label(egui::RichText::new(count_text).small().color(egui::Color32::GRAY));
            });

            // Options group
            ui.group(|ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Options de conversion").strong());

                ui.checkbox(
                    &mut self.settings.recursive,
                    "Inclure les sous-dossiers lors de l'ajout d'un dossier (récursif)",
                );
                ui.checkbox(
                    &mut self.settings.preserve_structure,
                    "Conserver l'arborescence des sous-dossiers dans le dossier de sortie",
                )
                .on_hover_text(
                    "Si coché, les fichiers conservent leur arborescence relative au lieu d'être regroupés à plat.",
                );

                // Conflict policy
                ui.horizontal(|ui| {
                    ui.label("Si le fichier .md existe déjà :");
                    let current_label = match self.settings.conflict_policy {
                        ConflictPolicy::Rename => "Renommer automatiquement (fichier_1.md)",
                        ConflictPolicy::Overwrite => "Écraser le fichier existant",
                        ConflictPolicy::Skip => "Ignorer la conversion du fichier",
                    };
                    egui::ComboBox::from_id_salt("conflict_policy_combo")
                        .selected_text(current_label)
                        .width(280.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.settings.conflict_policy,
                                ConflictPolicy::Rename,
                                "Renommer automatiquement (fichier_1.md)",
                            );
                            ui.selectable_value(
                                &mut self.settings.conflict_policy,
                                ConflictPolicy::Overwrite,
                                "Écraser le fichier existant",
                            );
                            ui.selectable_value(
                                &mut self.settings.conflict_policy,
                                ConflictPolicy::Skip,
                                "Ignorer la conversion du fichier",
                            );
                        });
                });

                // OCR row
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled(
                        self.ocr_status.available,
                        egui::Checkbox::new(
                            &mut self.settings.use_ocr,
                            "Activer l'OCR pour les images (Tesseract)",
                        ),
                    );

                    ui.label("Langue :");
                    let current_lang_label = match &self.settings.ocr_lang {
                        None => "Auto (fra+eng)".to_string(),
                        Some(l) if l == "fra+eng" => "fra+eng (Français + Anglais)".to_string(),
                        Some(l) => l.clone(),
                    };

                    ui.add_enabled_ui(self.ocr_status.available, |ui| {
                        egui::ComboBox::from_id_salt("ocr_lang_combo")
                            .selected_text(current_lang_label)
                            .width(180.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.settings.ocr_lang,
                                    None,
                                    "Auto (fra+eng)",
                                );
                                let has_fra = self.ocr_status.languages.iter().any(|l| l == "fra");
                                let has_eng = self.ocr_status.languages.iter().any(|l| l == "eng");
                                if has_fra && has_eng {
                                    ui.selectable_value(
                                        &mut self.settings.ocr_lang,
                                        Some("fra+eng".to_string()),
                                        "fra+eng (Français + Anglais)",
                                    );
                                }
                                for lang in &self.ocr_status.languages {
                                    if !lang.eq_ignore_ascii_case("osd") {
                                        ui.selectable_value(
                                            &mut self.settings.ocr_lang,
                                            Some(lang.clone()),
                                            lang,
                                        );
                                    }
                                }
                            });
                    });

                    if ui.button("⚙ Configurer Tesseract...").clicked() {
                        self.tesseract_dialog_text = self.settings.custom_tesseract_path.clone();
                        self.tesseract_dialog_open = true;
                    }
                });

                let ocr_color = if self.ocr_status.available {
                    egui::Color32::from_rgb(46, 125, 50)
                } else {
                    egui::Color32::from_rgb(198, 40, 40)
                };
                ui.colored_label(ocr_color, &self.ocr_status.message);
            });

            // Output directory group
            ui.group(|ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Dossier de destination").strong());
                ui.horizontal(|ui| {
                    let edit_width = (ui.available_width() - 190.0).max(160.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.output_dir_text)
                            .desired_width(edit_width),
                    );
                    if ui.button("Parcourir...").clicked() {
                        let current = PathBuf::from(self.output_dir_text.trim());
                        let mut dlg =
                            rfd::FileDialog::new().set_title("Sélectionner le dossier de destination");
                        if current.exists() {
                            dlg = dlg.set_directory(&current);
                        }
                        if let Some(folder) = dlg.pick_folder() {
                            self.output_dir_text = folder.display().to_string();
                            self.settings.output_dir = folder;
                            self.settings.save();
                        }
                    }
                    if ui.button("📂 Ouvrir").clicked() {
                        let dir = PathBuf::from(self.output_dir_text.trim());
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = open::that(&dir);
                    }
                });
            });

            // Supported formats footer (no Outlook .msg / no Audio)
            ui.label(
                egui::RichText::new(
                    "Formats supportés : PDF, Word (.docx, .doc), Excel (.xlsx, .xls, .csv), \
                    PowerPoint (.pptx, .ppt), Web (.html, .htm, .xhtml), Texte (.txt, .json, .xml), \
                    E-books (.epub), Notebooks (.ipynb), Archives (.zip), \
                    Images (.png, .jpg, .jpeg, .webp, .tiff, .gif, .bmp)",
                )
                .small()
                .color(egui::Color32::from_gray(110)),
            );

            // Action row
            ui.horizontal(|ui| {
                let can_convert = !self.input_paths.is_empty() && !self.progress_modal.is_converting;
                let primary_width = (ui.available_width() * 0.66).max(200.0);
                let convert_btn = egui::Button::new(
                    egui::RichText::new("🚀 Lancer la conversion")
                        .strong()
                        .size(15.0)
                        .color(if can_convert {
                            egui::Color32::WHITE
                        } else {
                            egui::Color32::from_gray(100)
                        }),
                )
                .fill(if can_convert {
                    egui::Color32::from_rgb(0, 120, 212)
                } else {
                    egui::Color32::from_gray(204)
                })
                .min_size(egui::vec2(primary_width, 42.0));

                if ui.add_enabled(can_convert, convert_btn).clicked() {
                    self.start_conversion(&ctx);
                }

                let preview_width = ui.available_width().max(120.0);
                if ui
                    .add_enabled(
                        !self.last_converted_files.is_empty(),
                        egui::Button::new("👁 Dernier aperçu")
                            .min_size(egui::vec2(preview_width, 42.0)),
                    )
                    .clicked()
                {
                    self.viewer_modal
                        .open_files(self.last_converted_files.clone());
                }
            });

            // Status bar
            ui.vertical_centered(|ui| {
                ui.label(&self.status_text);
            });
        });

        // Modals & overlays
        match self.progress_modal.show(&ctx) {
            ProgressAction::None => {}
            ProgressAction::Finished(files) => {
                self.status_text = "Prêt".to_string();
                if !files.is_empty() {
                    self.last_converted_files = files;
                }
            }
            ProgressAction::OpenPreview(files) => {
                self.viewer_modal.open_files(files);
            }
        }

        self.viewer_modal.show(&ctx);
        self.draw_tesseract_dialog(&ctx);
        self.draw_confirm_close_dialog(&ctx);
        self.draw_drag_overlay(&ctx);
    }
}
