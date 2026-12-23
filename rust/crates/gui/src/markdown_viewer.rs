use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewerTab {
    Rendered,
    Raw,
}

pub struct MarkdownViewerModal {
    pub open: bool,
    files: Vec<PathBuf>,
    labels: Vec<String>,
    selected_index: usize,
    active_tab: ViewerTab,
    content: String,
    cache: CommonMarkCache,
    copied_at: Option<Instant>,
}

impl Default for MarkdownViewerModal {
    fn default() -> Self {
        Self {
            open: false,
            files: Vec::new(),
            labels: Vec::new(),
            selected_index: 0,
            active_tab: ViewerTab::Rendered,
            content: String::new(),
            cache: CommonMarkCache::default(),
            copied_at: None,
        }
    }
}

impl MarkdownViewerModal {
    pub fn open_files(&mut self, markdown_files: Vec<PathBuf>) {
        self.files = markdown_files
            .into_iter()
            .filter(|p| p.exists())
            .collect();

        let mut name_counts: HashMap<String, usize> = HashMap::new();
        for f in &self.files {
            let name = f
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("document.md")
                .to_string();
            *name_counts.entry(name).or_insert(0) += 1;
        }

        self.labels = self
            .files
            .iter()
            .map(|f| {
                let name = f
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("document.md");
                if name_counts.get(name).copied().unwrap_or(0) > 1 {
                    let parent = f
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("");
                    format!("{parent}/{name}")
                } else {
                    name.to_string()
                }
            })
            .collect();

        self.selected_index = 0;
        self.active_tab = ViewerTab::Rendered;
        self.copied_at = None;
        self.load_selected();
        self.open = true;
    }

    fn current_file(&self) -> Option<&PathBuf> {
        self.files.get(self.selected_index)
    }

    fn load_selected(&mut self) {
        self.content = match self.current_file() {
            Some(path) => match std::fs::read_to_string(path) {
                Ok(text) => text,
                Err(err) => format!("Erreur de lecture: {err}"),
            },
            None => String::new(),
        };
        self.cache = CommonMarkCache::default();
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }

        let mut keep_open = self.open;
        let mut close_clicked = false;
        let mut reload_needed = false;

        egui::Window::new("Aperçu Markdown - MarkItDown")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(true)
            .default_size([760.0, 560.0])
            .min_size([480.0, 320.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                // Top bar
                ui.horizontal(|ui| {
                    ui.label("Fichier :");
                    let selected_label = self
                        .labels
                        .get(self.selected_index)
                        .map(String::as_str)
                        .unwrap_or("(aucun)");

                    egui::ComboBox::from_id_salt("md_viewer_file_combo")
                        .selected_text(selected_label)
                        .width(360.0)
                        .show_ui(ui, |ui| {
                            for (idx, label) in self.labels.iter().enumerate() {
                                let tooltip = self.files[idx].display().to_string();
                                let resp = ui
                                    .selectable_value(&mut self.selected_index, idx, label)
                                    .on_hover_text(tooltip);
                                if resp.changed() {
                                    reload_needed = true;
                                }
                            }
                        });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                self.current_file().is_some(),
                                egui::Button::new("Ouvrir dans l'éditeur système"),
                            )
                            .clicked()
                        {
                            if let Some(file) = self.current_file() {
                                let _ = open::that(file);
                            }
                        }
                    });
                });

                ui.add_space(6.0);

                // Tabs
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.active_tab, ViewerTab::Rendered, "Rendu visuel");
                    ui.selectable_value(
                        &mut self.active_tab,
                        ViewerTab::Raw,
                        "Code source (.md)",
                    );
                });
                ui.separator();

                // Main viewer area
                let available_height = (ui.available_height() - 42.0).max(120.0);
                if self.files.is_empty() {
                    ui.allocate_ui(egui::vec2(ui.available_width(), available_height), |ui| {
                        ui.label(egui::RichText::new("Aucun fichier à afficher").italics());
                    });
                } else {
                    match self.active_tab {
                        ViewerTab::Rendered => {
                            egui::ScrollArea::vertical()
                                .id_salt("md_viewer_rendered_scroll")
                                .max_height(available_height)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    CommonMarkViewer::new().show(
                                        ui,
                                        &mut self.cache,
                                        &self.content,
                                    );
                                });
                        }
                        ViewerTab::Raw => {
                            egui::ScrollArea::both()
                                .id_salt("md_viewer_raw_scroll")
                                .max_height(available_height)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let mut readonly_text = self.content.as_str();
                                    ui.add_sized(
                                        [ui.available_width(), available_height],
                                        egui::TextEdit::multiline(&mut readonly_text)
                                            .font(egui::TextStyle::Monospace)
                                            .code_editor(),
                                    );
                                });
                        }
                    }
                }

                ui.separator();

                // Bottom actions
                ui.horizontal(|ui| {
                    let recently_copied = self
                        .copied_at
                        .map(|t| t.elapsed() < Duration::from_secs(2))
                        .unwrap_or(false);
                    if recently_copied {
                        ctx.request_repaint_after(Duration::from_millis(250));
                    }
                    let copy_label = if recently_copied {
                        "✓ Copié !"
                    } else {
                        "📋 Copier le Markdown"
                    };

                    if ui.button(copy_label).clicked() {
                        ctx.copy_text(self.content.clone());
                        self.copied_at = Some(Instant::now());
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Fermer").clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });

        if reload_needed {
            self.load_selected();
        }
        if close_clicked || !keep_open {
            self.open = false;
        }
    }
}
