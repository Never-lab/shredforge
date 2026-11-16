//! What is shown while a job runs and when it has finished.

use super::app::App;
use super::theme::{pal, regular, semibold, Icon};
use super::widgets;
use crate::report::{JobKind, Outcome, Report};
use crate::shred::ItemStatus;
use crate::util::{group_digits, human_duration, human_size, middle_elide};
use eframe::egui::{
    self, vec2, Align, Align2, CornerRadius, Frame, Layout, Margin, RichText, Sense, Ui, Vec2,
};
use std::path::PathBuf;

impl App {
    pub(super) fn running_ui(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let Some(r) = &self.running else { return };
        let paused = r.ctl.is_paused();
        let cancelling = r.ctl.is_cancelled();
        let pr = r.progress.clone();
        let elapsed = r
            .fixed_elapsed
            .unwrap_or_else(|| r.started.elapsed().as_secs());
        let speed = r.speed;
        let title = r.title.clone();
        let kind = r.kind;
        Self::page_header(
            ui,
            &title,
            match kind {
                JobKind::Volume | JobKind::Disk => {
                    "Do not unplug the drive or let the PC sleep until this has finished"
                }
                JobKind::FreeSpace => {
                    "The drive is full while this runs; the space is released at the end"
                }
                _ => "You can pause or cancel at any time; files already shredded stay shredded",
            },
            |_| {},
        );
        let fraction = if pr.total > 0 {
            pr.done as f32 / pr.total as f32
        } else {
            0.0
        };
        let (mut toggle_pause, mut cancel) = (false, false);
        widgets::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            let phase = if cancelling {
                "Cancelling…".to_string()
            } else if paused {
                "Paused".to_string()
            } else if pr.passes > 0 && !pr.pass_label.is_empty() {
                format!(
                    "{} · pass {} of {} ({})",
                    pr.phase, pr.pass, pr.passes, pr.pass_label
                )
            } else {
                pr.phase.clone()
            };
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 34.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if !paused && !cancelling {
                        ui.add(egui::Spinner::new().size(18.0).color(p.accent));
                    }
                    ui.label(RichText::new(phase).font(semibold(17.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.1} %", fraction * 100.0))
                                .font(semibold(22.0)),
                        );
                    });
                },
            );
            widgets::progress_bar(ui, fraction, if paused { p.warn } else { p.accent }, 14.0);
            ui.label(
                RichText::new(if pr.total > 0 {
                    format!("{} of {}", human_size(pr.done), human_size(pr.total))
                } else {
                    "Working out how much there is to do".to_string()
                })
                .color(p.muted),
            );
            ui.add_space(2.0);
            widgets::divider(ui);
            let w = (ui.available_width() - 24.0) / 4.0;
            ui.horizontal(|ui| {
                let left = pr.total.saturating_sub(pr.done);
                let eta = if speed > 1.0 && !paused && pr.total > 0 {
                    human_duration((left as f64 / speed) as u64)
                } else {
                    "—".to_string()
                };
                widgets::stat(
                    ui,
                    w,
                    "Speed",
                    &if speed > 1.0 && !paused {
                        format!("{}/s", human_size(speed as u64))
                    } else {
                        "—".to_string()
                    },
                );
                widgets::stat(ui, w, "Time left", &eta);
                widgets::stat(ui, w, "Elapsed", &human_duration(elapsed));
                if pr.items_total > 0 {
                    widgets::stat(
                        ui,
                        w,
                        "Files",
                        &format!(
                            "{} of {}",
                            group_digits(pr.items_done),
                            group_digits(pr.items_total)
                        ),
                    );
                } else {
                    widgets::stat(
                        ui,
                        w,
                        "Passes",
                        &format!("{} of {}", pr.pass.max(1), pr.passes.max(1)),
                    );
                }
            });
            widgets::divider(ui);
            ui.label(RichText::new("Working on").size(12.0).color(p.faint));
            ui.add_space(-6.0);
            ui.add(
                egui::Label::new(RichText::new(middle_elide(&pr.item, 110)).size(13.5)).truncate(),
            );
        });
        ui.add_space(10.0);
        if matches!(kind, JobKind::Files | JobKind::RecycleBin) {
            widgets::card(ui, |ui| {
                widgets::section(ui, "What happens to each file");
                ui.spacing_mut().item_spacing.y = 3.0;
                let steps = [
                    "Read-only, hidden and system attributes are cleared",
                    "Alternate data streams are overwritten and removed",
                    "The data is overwritten in place with every pass and flushed to the drive",
                    "The unused tail of the last cluster is overwritten too",
                    "The file is cut to zero length and its dates are reset",
                    "Its name is replaced by random names of the same length, then it is deleted",
                ];
                for (n, step) in steps.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}", n + 1))
                                .font(semibold(13.0))
                                .color(p.accent),
                        );
                        ui.label(RichText::new(*step).size(13.0).color(p.muted));
                    });
                }
                ui.label(
                    RichText::new("Folders are emptied first and then removed the same way. Links are removed without touching what they point to.")
                        .size(12.5)
                        .color(p.faint),
                );
            });
            ui.add_space(10.0);
        }
        widgets::right_row(ui, 38.0, |ui| {
            if widgets::danger_button(ui, &Icon::STOP.with("Cancel"), !cancelling).clicked() {
                cancel = true;
            }
            let label = if paused {
                Icon::PLAY.with("Resume")
            } else {
                Icon::PAUSE.with("Pause")
            };
            if widgets::ghost_button_enabled(ui, &label, !cancelling).clicked() {
                toggle_pause = true;
            }
            ui.label(
                RichText::new("Cancelling stops at the next safe point; a report is still written")
                    .size(12.5)
                    .color(p.muted),
            );
        });
        if let Some(r) = &self.running {
            if toggle_pause {
                r.ctl.set_paused(!paused);
            }
            if cancel {
                r.ctl.set_paused(false);
                r.ctl.cancel();
            }
        }
    }

    pub(super) fn done_ui(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let Some(report) = self.done.clone() else {
            return;
        };
        let (icon, color, headline) = match report.outcome {
            Outcome::Completed => (Icon::DONE, p.ok, "Shredded"),
            Outcome::Problems => (Icon::WARNING, p.warn, "Finished, with problems"),
            Outcome::Cancelled => (Icon::STOP, p.warn, "Cancelled"),
            Outcome::Refused => (Icon::LOCK, p.danger, "Refused by a safety rule"),
            Outcome::Failed => (Icon::ERROR, p.danger, "Failed"),
            Outcome::DryRun => (Icon::INFO, p.info, "Dry run finished"),
        };
        let in_use: Vec<PathBuf> = report
            .items
            .iter()
            .filter(|i| i.status == ItemStatus::InUse)
            .map(|i| PathBuf::from(&i.path))
            .collect();
        let (mut close, mut export, mut folder, mut later) = (false, false, false, false);
        let buttons_h = 58.0;
        let body_h = (ui.available_height() - buttons_h).max(200.0);
        egui::ScrollArea::vertical()
            .max_height(body_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                widgets::card(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 64.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
                            ui.painter().circle_filled(
                                rect.center(),
                                28.0,
                                color.gamma_multiply(0.16),
                            );
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                icon.glyph(),
                                regular(26.0),
                                color,
                            );
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(RichText::new(headline).font(semibold(22.0)));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{} · {}",
                                            report.title, report.method
                                        ))
                                        .color(p.muted),
                                    )
                                    .truncate(),
                                );
                            });
                        },
                    );
                    widgets::divider(ui);
                    let w = (ui.available_width() - 32.0) / 5.0;
                    ui.horizontal(|ui| {
                        widgets::stat(ui, w, "Written", &human_size(report.bytes_written));
                        widgets::stat(ui, w, "Time", &human_duration(report.seconds));
                        match report.kind {
                            JobKind::Files | JobKind::RecycleBin => {
                                widgets::stat(ui, w, "Files", &group_digits(report.files));
                                widgets::stat(ui, w, "Folders", &group_digits(report.folders));
                            }
                            _ => {
                                widgets::stat(ui, w, "Passes", &report.passes.len().to_string());
                                widgets::stat(
                                    ui,
                                    w,
                                    "Device",
                                    report
                                        .device
                                        .as_ref()
                                        .map(|d| d.name.as_str())
                                        .unwrap_or("—"),
                                );
                            }
                        }
                        widgets::stat(ui, w, "Problems", &group_digits(report.problems));
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Verification").size(12.5).color(p.faint));
                        let vcolor = match report.verify_passed {
                            Some(true) => p.ok,
                            Some(false) => p.danger,
                            None => p.muted,
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(&report.verification).size(13.0).color(vcolor),
                            )
                            .truncate(),
                        );
                    });
                });
                for n in &report.notes {
                    widgets::note(ui, Icon::INFO, p.info, n);
                }
                for e in &report.errors {
                    widgets::note(ui, Icon::ERROR, p.danger, e);
                }
                let problems: Vec<_> = report
                    .items
                    .iter()
                    .filter(|i| i.status.is_problem())
                    .collect();
                if !problems.is_empty() {
                    widgets::card(ui, |ui| {
                        widgets::section(ui, "Not shredded");
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for i in problems.iter().take(200) {
                            ui.horizontal_top(|ui| {
                                widgets::badge(
                                    ui,
                                    i.status.label(),
                                    if i.status == ItemStatus::InUse {
                                        p.warn
                                    } else {
                                        p.danger
                                    },
                                );
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.add(
                                        egui::Label::new(RichText::new(&i.path).size(13.5))
                                            .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&i.detail).size(12.5).color(p.muted),
                                        )
                                        .wrap(),
                                    );
                                });
                            });
                        }
                        if problems.len() > 200 {
                            ui.label(
                                RichText::new(format!(
                                    "… and {} more, all in the report",
                                    problems.len() - 200
                                ))
                                .color(p.muted),
                            );
                        }
                    });
                }
            });
        ui.add_space(10.0);
        Frame::new().inner_margin(Margin::same(0)).corner_radius(CornerRadius::same(0)).show(ui, |ui| {
            widgets::right_row(ui, 38.0, |ui| {
                if widgets::primary_button(ui, "Done", true).clicked() {
                    close = true;
                }
                if widgets::ghost_button(ui, &Icon::EXPORT.with("Save report as…")).clicked() {
                    export = true;
                }
                if widgets::ghost_button(ui, &Icon::FOLDER_OPEN.with("Reports folder")).clicked() {
                    folder = true;
                }
                if !in_use.is_empty()
                    && widgets::ghost_button(ui, "Offer the files in use again at next sign-in")
                        .on_hover_text("ShredForge opens once after you next sign in, with these files in the list. Nothing is shredded without your confirmation.")
                        .clicked()
                {
                    later = true;
                }
            });
        });
        if export {
            self.export_report(&report);
        }
        if folder {
            let dir = self.app_dir.join("reports");
            self.open_in_shell(&dir.to_string_lossy());
        }
        if later {
            if self.demo {
                self.toast("Demo mode: nothing is scheduled.", false);
            } else {
                let exe = std::env::current_exe().unwrap_or_default();
                match crate::handoff::schedule(
                    &self.app_dir,
                    crate::handoff::RUN_ONCE,
                    &exe,
                    &in_use,
                ) {
                    Ok(()) => self.toast(
                        "ShredForge will offer these files after your next sign-in.",
                        false,
                    ),
                    Err(e) => self.toast(e, true),
                }
            }
        }
        if close {
            self.done = None;
        }
    }

    pub(super) fn export_report(&mut self, report: &Report) {
        if self.demo {
            self.toast("Demo mode: reports are not saved.", false);
            return;
        }
        let file = rfd::FileDialog::new()
            .set_title("Save the erasure report")
            .set_file_name(format!("ShredForge-report-{}.html", report.id))
            .add_filter("Web page", &["html"])
            .add_filter("Text", &["txt"])
            .add_filter("JSON", &["json"])
            .save_file();
        if let Some(path) = file {
            match report.export(&path) {
                Ok(()) => self.toast("Report saved.", false),
                Err(e) => self.toast(e, true),
            }
        }
    }
}
