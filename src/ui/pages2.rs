//! The Reports, Algorithms and Settings pages.

use super::app::{App, PickTarget};
use super::theme::{self, pal, regular, semibold, Icon};
use super::widgets;
use crate::context_menu::{self, MenuStatus};
use crate::core::Verify;
use crate::method::{Method, HONEST_NOTE};
use crate::report::Outcome;
use crate::settings::ThemeChoice;
use eframe::egui::{
    self, pos2, vec2, Align, CornerRadius, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, Ui,
};

impl App {
    // ----------------------------------------------------------------------------------
    // Reports
    // ----------------------------------------------------------------------------------

    pub(super) fn reports_ui(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let mut open_folder = false;
        Self::page_header(
            ui,
            "Reports",
            "An erasure report is kept for every job: what, how, when, and what went wrong",
            |ui| {
                if widgets::ghost_button(ui, &Icon::FOLDER_OPEN.with("Reports folder")).clicked() {
                    open_folder = true;
                }
            },
        );
        if open_folder {
            let dir = self.app_dir.join("reports");
            self.open_in_shell(&dir.to_string_lossy());
        }
        if self.reports.is_empty() {
            widgets::card(ui, |ui| {
                ui.set_min_height((ui.available_height() - 40.0).max(300.0));
                widgets::empty_state(
                    ui,
                    Icon::HISTORY,
                    p.muted,
                    "No reports yet",
                    "Every finished, cancelled or refused job leaves a report here.",
                );
            });
            return;
        }
        self.report_open = self.report_open.min(self.reports.len() - 1);
        let h = ui.available_height() - 4.0;
        let mut open = self.report_open;
        let (mut export, mut delete) = (false, false);
        ui.horizontal_top(|ui| {
            // The list.
            ui.allocate_ui_with_layout(vec2(350.0, h), Layout::top_down(Align::Min), |ui| {
                Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(334.0);
                        ui.set_height(h - 18.0);
                        egui::ScrollArea::vertical()
                            .id_salt("report-list")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for (i, r) in self.reports.iter().enumerate() {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 58.0),
                                        Sense::click(),
                                    );
                                    if i == open {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(9),
                                            p.selected,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(9),
                                            p.hover,
                                        );
                                    }
                                    let color = outcome_color(&p, r.outcome);
                                    ui.painter().circle_filled(
                                        rect.left_center() + vec2(14.0, -9.0),
                                        4.0,
                                        color,
                                    );
                                    let line = Rect::from_min_max(
                                        pos2(rect.left() + 28.0, rect.top() + 8.0),
                                        pos2(rect.right() - 10.0, rect.top() + 28.0),
                                    );
                                    widgets::text_in(ui, line, &r.title, semibold(14.0), p.text);
                                    widgets::text_in(
                                        ui,
                                        line.translate(vec2(0.0, 21.0)),
                                        &format!(
                                            "{} · {}",
                                            r.finished.get(..16).unwrap_or(&r.finished),
                                            r.kind.label()
                                        ),
                                        regular(12.5),
                                        p.muted,
                                    );
                                    if resp.clicked() {
                                        open = i;
                                    }
                                }
                            });
                    });
            });
            // The details.
            let r = &self.reports[open];
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), h),
                Layout::top_down(Align::Min),
                |ui| {
                    Frame::new()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(16))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_height(h - 34.0);
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), 36.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    widgets::badge(
                                        ui,
                                        r.outcome.label(),
                                        outcome_color(&p, r.outcome),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if widgets::icon_button(
                                            ui,
                                            Icon::DELETE,
                                            "Delete this report",
                                        )
                                        .clicked()
                                        {
                                            delete = true;
                                        }
                                        if widgets::ghost_button(ui, &Icon::EXPORT.with("Save as…"))
                                            .clicked()
                                        {
                                            export = true;
                                        }
                                    });
                                },
                            );
                            ui.add(
                                egui::Label::new(RichText::new(&r.title).font(semibold(18.0)))
                                    .truncate(),
                            );
                            ui.add_space(2.0);
                            egui::ScrollArea::vertical()
                                .id_salt("report-detail")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    for (k, v) in r.facts().into_iter().skip(1) {
                                        if k == "Target" || k == "Result" {
                                            continue;
                                        }
                                        ui.horizontal_top(|ui| {
                                            widgets::label_cell(ui, 170.0, k);
                                            ui.add(
                                                egui::Label::new(RichText::new(v).size(13.5))
                                                    .wrap(),
                                            );
                                        });
                                    }
                                    for n in &r.notes {
                                        ui.add_space(5.0);
                                        widgets::note(ui, Icon::INFO, p.info, n);
                                    }
                                    for e in &r.errors {
                                        ui.add_space(5.0);
                                        widgets::note(ui, Icon::ERROR, p.danger, e);
                                    }
                                    if !r.items.is_empty() {
                                        ui.add_space(8.0);
                                        widgets::section(ui, "Items");
                                        for i in r.items.iter().take(300) {
                                            ui.horizontal(|ui| {
                                                let color = if i.status.is_problem() {
                                                    p.danger
                                                } else {
                                                    p.muted
                                                };
                                                let (cell, _) = ui.allocate_exact_size(
                                                    vec2(96.0, 20.0),
                                                    Sense::hover(),
                                                );
                                                widgets::text_in(
                                                    ui,
                                                    cell,
                                                    i.status.label(),
                                                    regular(12.5),
                                                    color,
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&i.path).size(13.0),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(if i.detail.is_empty() {
                                                    &i.path
                                                } else {
                                                    &i.detail
                                                });
                                            });
                                        }
                                        let more = r.items.len().saturating_sub(300) as u64
                                            + r.items_not_listed;
                                        if more > 0 {
                                            ui.label(
                                                RichText::new(format!(
                                                    "… and {} more in the saved report",
                                                    crate::util::group_digits(more)
                                                ))
                                                .color(p.muted),
                                            );
                                        }
                                    }
                                });
                        });
                },
            );
        });
        self.report_open = open;
        if export {
            let r = self.reports[open].clone();
            self.export_report(&r);
        }
        if delete {
            if self.demo {
                self.toast("Demo mode: reports are not deleted.", false);
            } else {
                let id = self.reports[open].id.clone();
                crate::report::delete(&self.app_dir.join("reports"), &id);
                self.reports = crate::report::load_all(&self.app_dir.join("reports"));
                self.report_open = 0;
            }
        }
    }

    // ----------------------------------------------------------------------------------
    // Algorithms
    // ----------------------------------------------------------------------------------

    pub(super) fn methods_ui(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        Self::page_header(ui, "Algorithms", HONEST_NOTE, |_| {});
        let methods = self.settings.methods();
        let mut pick: Option<String> = None;
        let mut make_default: Option<String> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            // The custom pass editor.
            widgets::card(ui, |ui| {
                widgets::section(ui, "Custom passes");
                ui.label(
                    RichText::new("A comma-separated list. Each pass is zeros, ones, random, or hex bytes to repeat, such as 55 or 92 49 24.")
                        .size(12.5)
                        .color(p.muted),
                );
                let parsed = Method::custom(&self.custom_draft);
                let changed = self.custom_draft.trim() != self.settings.custom_passes.trim();
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), Layout::left_to_right(Align::Center), |ui| {
                    let edit = egui::TextEdit::singleline(&mut self.custom_draft)
                        .desired_width((ui.available_width() - 250.0).max(200.0))
                        .hint_text("random, 00, ff, random")
                        .font(regular(14.5));
                    ui.add(edit);
                    if widgets::primary_button(ui, "Save", parsed.is_ok() && changed).clicked() {
                        self.settings.custom_passes = self.custom_draft.trim().to_string();
                        self.save_settings();
                        self.toast("Custom passes saved.", false);
                    }
                    if widgets::ghost_button_enabled(ui, "Use custom", parsed.is_ok() && !changed).clicked() {
                        pick = Some("custom".into());
                    }
                });
                match &parsed {
                    Ok(m) => ui.label(
                        RichText::new(format!("{}: {} · {}", m.pass_count(), m.pass_list(), m.time_factor()))
                            .size(12.5)
                            .color(p.ok),
                    ),
                    Err(e) => ui.label(RichText::new(e).size(12.5).color(p.danger)),
                };
            });

            widgets::card(ui, |ui| {
                widgets::section(ui, "All algorithms");
                ui.label(
                    RichText::new("Click one to use it for the next job. Published standards and academic methods are implemented with their commonly cited pass sequences.")
                        .size(12.5)
                        .color(p.muted),
                );
                ui.spacing_mut().item_spacing.y = 0.0;
                for (n, m) in methods.iter().enumerate() {
                    if n > 0 {
                        widgets::divider(ui);
                    }
                    let active = m.id == self.method_id;
                    let is_default = m.id == self.settings.method;
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
                    if active {
                        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 2.0)), CornerRadius::same(9), p.selected);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 2.0)), CornerRadius::same(9), p.hover);
                    }
                    let c = rect.left_center() + vec2(20.0, 0.0);
                    ui.painter()
                        .circle_stroke(c, 8.0, Stroke::new(1.5_f32, if active { p.accent } else { p.faint }));
                    if active {
                        ui.painter().circle_filled(c, 4.5, p.accent);
                    }
                    let w = rect.width();
                    let text = Rect::from_min_max(
                        pos2(rect.left() + 42.0, rect.top() + 9.0),
                        pos2(rect.left() + w * 0.50, rect.top() + 29.0),
                    );
                    widgets::text_in(ui, text, &m.name, semibold(14.5), p.text);
                    widgets::text_in(ui, text.translate(vec2(0.0, 21.0)), &m.summary, regular(12.5), p.muted);
                    let passes = Rect::from_min_max(
                        pos2(rect.left() + w * 0.52, rect.top() + 9.0),
                        pos2(rect.right() - 236.0, rect.top() + 29.0),
                    );
                    widgets::text_in(ui, passes, &m.pass_list(), regular(12.5), p.text);
                    widgets::text_in(ui, passes.translate(vec2(0.0, 21.0)), &m.time_factor(), regular(12.0), p.faint);
                    let speed = m.speed();
                    let color = match speed {
                        "Fastest" | "Fast" => p.ok,
                        "Slow" => p.warn,
                        _ => p.danger,
                    };
                    let badge = Rect::from_min_max(
                        pos2(rect.right() - 224.0, rect.top()),
                        pos2(rect.right() - 130.0, rect.bottom()),
                    );
                    widgets::paint_badge(ui, badge, speed, color);
                    let slot = Rect::from_min_size(pos2(rect.right() - 122.0, rect.center().y - 14.0), vec2(118.0, 28.0));
                    if is_default {
                        widgets::paint_badge(ui, slot, "Default", p.accent);
                    } else {
                        if super::pages::outline_button(ui, slot, ("default", n), "Make default", p.muted) {
                            make_default = Some(m.id.clone());
                        }
                    }
                    if resp.clicked() && make_default.is_none() {
                        pick = Some(m.id.clone());
                    }
                }
            });
            ui.add_space(6.0);
        });
        if let Some(id) = make_default {
            self.settings.method = id.clone();
            self.method_id = id;
            self.save_settings();
        } else if let Some(id) = pick {
            self.method_id = id;
        }
    }

    // ----------------------------------------------------------------------------------
    // Settings
    // ----------------------------------------------------------------------------------

    pub(super) fn settings_ui(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        Self::page_header(ui, "Settings", "Saved automatically", |_| {});
        let before = self.settings.clone();
        let (mut open_data, mut about, mut pick_default) = (false, false, false);
        let mut menu_toggle = false;
        let default_name = self.settings.default_method().name;
        let menu_on = self.menu_status != MenuStatus::Off;
        let menu_note = match self.menu_status {
            MenuStatus::On => "\"Shred with ShredForge\" appears when you right-click files, folders, drives and the Recycle Bin. On Windows 11 look under \"Show more options\". It always opens the confirmation first.",
            MenuStatus::OtherCopy => "The entry exists but points at a different copy of ShredForge. Switch it off and on again to point it at this one.",
            MenuStatus::Off => "Adds \"Shred with ShredForge\" to the right-click menu of files, folders, drives and the Recycle Bin, for your account only. It always opens the confirmation first.",
        };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(840.0);
            ui.spacing_mut().item_spacing.y = 12.0;

            let row = |ui: &mut Ui, title: &str, text: &str, control: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 330.0).max(200.0));
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(title).font(regular(14.5)));
                        ui.add(egui::Label::new(RichText::new(text).size(12.5).color(p.muted)).wrap());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| control(ui));
                });
            };
            let s = &mut self.settings;

            widgets::card(ui, |ui| {
                widgets::section(ui, "Appearance");
                ui.add_space(2.0);
                row(ui, "Theme", "\"System\" follows the Windows light or dark setting.", &mut |ui| {
                    let options = [ThemeChoice::Dark, ThemeChoice::Light, ThemeChoice::System];
                    let current = options.iter().position(|t| *t == s.theme).unwrap_or(0);
                    if let Some(i) = widgets::segmented(ui, &["Dark", "Light", "System"], current) {
                        s.theme = options[i];
                    }
                });
            });

            widgets::card(ui, |ui| {
                widgets::section(ui, "Shredding");
                ui.add_space(2.0);
                row(ui, "Default algorithm", &default_name, &mut |ui| {
                    if widgets::ghost_button(ui, "Change…").clicked() {
                        pick_default = true;
                    }
                });
                widgets::divider(ui);
                row(
                    ui,
                    "Verify files",
                    "Reads every file back after the last pass. About twice as slow. Algorithms that include verification do it anyway.",
                    &mut |ui| {
                        if widgets::toggle(ui, s.verify_files, true).clicked() {
                            s.verify_files = !s.verify_files;
                        }
                    },
                );
                widgets::divider(ui);
                row(
                    ui,
                    "Verify volumes and disks",
                    "Samples: a few hundred places spread over the device, in seconds. Everything: reads the whole device once more.",
                    &mut |ui| {
                        let options = [Verify::None, Verify::Sample, Verify::Full];
                        let current = options.iter().position(|v| *v == s.verify_devices).unwrap_or(1);
                        if let Some(i) = widgets::segmented(ui, &["Off", "Samples", "Everything"], current) {
                            s.verify_devices = options[i];
                        }
                    },
                );
                widgets::divider(ui);
                row(
                    ui,
                    "Scrub file names",
                    "Before deleting, each name is replaced this many times by a random one of the same length, so the old name does not stay in the folder's records.",
                    &mut |ui| {
                        let options = [0u8, 1, 3, 7];
                        let current = options.iter().position(|v| *v == s.rename_rounds).unwrap_or(2);
                        if let Some(i) = widgets::segmented(ui, &["Off", "1 time", "3 times", "7 times"], current) {
                            s.rename_rounds = options[i];
                        }
                    },
                );
            });

            widgets::card(ui, |ui| {
                widgets::section(ui, "Safety");
                ui.add_space(2.0);
                row(
                    ui,
                    "Type SHRED for folders and large jobs",
                    "An extra step before jobs that contain folders or more than 100 files. Volumes and disks always ask for their name.",
                    &mut |ui| {
                        if widgets::toggle(ui, s.typed_confirmation, true).clicked() {
                            s.typed_confirmation = !s.typed_confirmation;
                        }
                    },
                );
                ui.label(
                    RichText::new("Not adjustable: the Windows volume and its disk, the drive ShredForge runs from, the Windows and Program Files folders, your profile folder as a whole, other users' profiles and drive roots are always refused.")
                        .size(12.5)
                        .color(p.faint),
                );
            });

            widgets::card(ui, |ui| {
                widgets::section(ui, "Explorer");
                ui.add_space(2.0);
                row(ui, "Right-click menu", menu_note, &mut |ui| {
                    if widgets::toggle(ui, menu_on, true).clicked() {
                        menu_toggle = true;
                    }
                });
            });

            widgets::card(ui, |ui| {
                widgets::section(ui, "Reports");
                ui.add_space(2.0);
                row(
                    ui,
                    "Also save reports as web pages",
                    "A text report is always kept. The HTML copy is easier to print or hand to someone.",
                    &mut |ui| {
                        if widgets::toggle(ui, s.html_reports, true).clicked() {
                            s.html_reports = !s.html_reports;
                        }
                    },
                );
                widgets::divider(ui);
                row(ui, "Settings and reports", &self.app_dir.to_string_lossy(), &mut |ui| {
                    if widgets::ghost_button(ui, &Icon::FOLDER_OPEN.with("Open folder")).clicked() {
                        open_data = true;
                    }
                });
            });

            widgets::card(ui, |ui| {
                widgets::section(ui, "Keyboard");
                ui.add_space(2.0);
                let keys = [
                    ("Ctrl+O", "Add files"),
                    ("Ctrl+Shift+O", "Add a folder"),
                    ("Ctrl+Enter", "Shred the list (asks first)"),
                    ("Delete", "Remove the selected item from the list"),
                    ("Ctrl+1 … Ctrl+7", "Switch page"),
                    ("F5", "Refresh drives"),
                    ("F1", "About"),
                    ("Esc", "Close a dialog"),
                ];
                ui.spacing_mut().item_spacing.y = 4.0;
                for pair in keys.chunks(2) {
                    ui.horizontal(|ui| {
                        for (key, what) in pair {
                            let (cell, _) = ui.allocate_exact_size(vec2(390.0, 24.0), Sense::hover());
                            let used = widgets::paint_badge(ui, cell, key, p.muted);
                            let _ = used;
                            let text = Rect::from_min_max(pos2(cell.left() + 130.0, cell.top()), cell.max);
                            widgets::text_in(ui, text, what, regular(13.5), p.text);
                        }
                    });
                }
            });

            widgets::card(ui, |ui| {
                row(
                    ui,
                    &format!("ShredForge {}", env!("CARGO_PKG_VERSION")),
                    "Developed by Zheer Khalid · zheer.dev",
                    &mut |ui| {
                        if widgets::ghost_button(ui, &Icon::INFO.with("About")).clicked() {
                            about = true;
                        }
                    },
                );
            });
            ui.add_space(8.0);
        });

        if about {
            self.about_open = true;
        }
        if pick_default {
            self.picker = Some(PickTarget::Default);
        }
        if open_data {
            let dir = self.app_dir.to_string_lossy().into_owned();
            self.open_in_shell(&dir);
        }
        if menu_toggle {
            if self.demo {
                self.toast("Demo mode: the Explorer menu is not changed.", false);
            } else {
                let exe = std::env::current_exe().unwrap_or_default();
                let result = if menu_on {
                    context_menu::unregister(context_menu::CLASSES)
                } else {
                    context_menu::register(context_menu::CLASSES, &exe)
                };
                match result {
                    Ok(()) => self.toast(
                        if menu_on {
                            "Removed from the Explorer right-click menu."
                        } else {
                            "Added to the Explorer right-click menu."
                        },
                        false,
                    ),
                    Err(e) => self.toast(e, true),
                }
                self.menu_status = context_menu::status(context_menu::CLASSES, &exe);
            }
        }
        if self.settings != before {
            if self.settings.theme != before.theme {
                theme::apply_choice(ui.ctx(), self.settings.theme);
            }
            if self.settings.verify_files != before.verify_files {
                self.verify_files = self.settings.verify_files;
            }
            self.save_settings();
        }
    }
}

fn outcome_color(p: &super::theme::Palette, o: Outcome) -> eframe::egui::Color32 {
    match o {
        Outcome::Completed => p.ok,
        Outcome::Problems | Outcome::Cancelled => p.warn,
        Outcome::Refused | Outcome::Failed => p.danger,
        Outcome::DryRun => p.info,
    }
}
