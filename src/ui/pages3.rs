//! The Schedule page, its "New schedule" dialog, and the small drop window.

use super::app::{modal_frame, squash, App, PickTarget};
use super::theme::{pal, pal_ctx, regular, semibold, Icon};
use super::widgets;
use crate::method::Method;
use crate::schedule::{self, Schedule, What, When, TASK_PREFIX};
use crate::util::{display_path, plural};
use eframe::egui::{self, vec2, Align, Layout, RichText, Sense, Ui};
use std::path::PathBuf;

/// What the "New schedule" dialog is holding.
pub struct ScheduleDraft {
    /// 0 Recycle Bin, 1 free space, 2 folder contents.
    pub kind: usize,
    pub letter: Option<char>,
    pub folder: Option<PathBuf>,
    /// Why the chosen folder cannot be scheduled.
    pub refusal: Option<String>,
    /// 0 daily, 1 weekly, 2 monthly.
    pub when: usize,
    pub weekday: u8,
    pub monthday: u8,
    pub hour: u8,
    pub minute: u8,
    pub typed: String,
}

impl Default for ScheduleDraft {
    fn default() -> Self {
        ScheduleDraft {
            kind: 0,
            letter: None,
            folder: None,
            refusal: None,
            when: 1,
            weekday: 6,
            monthday: 1,
            hour: 3,
            minute: 0,
            typed: String::new(),
        }
    }
}

impl ScheduleDraft {
    pub fn what(&self) -> Option<What> {
        match self.kind {
            0 => Some(What::RecycleBin),
            1 => self.letter.map(|letter| What::FreeSpace { letter }),
            _ => match (&self.folder, &self.refusal) {
                (Some(folder), None) => Some(What::Contents {
                    folder: folder.clone(),
                }),
                _ => None,
            },
        }
    }

    pub fn when(&self) -> When {
        match self.when {
            0 => When::Daily,
            1 => When::Weekly {
                day: self.weekday.min(6),
            },
            _ => When::Monthly {
                day: self.monthday.clamp(1, 28),
            },
        }
    }

    /// The warning shown above the button: what will happen unattended.
    pub fn warning(&self) -> String {
        match self.kind {
            0 => "Every run shreds whatever is in your Recycle Bin at that moment, without asking again. Do not use the Recycle Bin as a place to keep things.".into(),
            1 => "Every run fills the free space of the volume and releases it again. Your files are not touched, but the drive is full while it runs, and on an SSD regular fills add wear.".into(),
            _ => "Every run shreds everything inside this folder at that moment, without asking again and with no way back. The folder itself stays. Never choose a folder that programs or other people save into.".into(),
        }
    }
}

fn field(ui: &mut Ui, label: &str, height: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), height),
        Layout::left_to_right(Align::Center),
        |ui| {
            widgets::label_cell(ui, 104.0, label);
            add(ui);
        },
    );
}

impl App {
    // ----------------------------------------------------------------------------------
    // Schedule
    // ----------------------------------------------------------------------------------

    /// `Last run 2026-11-23 03:00:04 · Completed`, from the saved reports.
    fn last_run(&self, s: &Schedule) -> String {
        let tag = format!("[{}]", s.id);
        self.reports
            .iter()
            .filter(|r| r.schedule.ends_with(&tag))
            .max_by(|a, b| a.started.cmp(&b.started))
            .map(|r| format!("Last run {} · {}", r.started, r.outcome.label()))
            .unwrap_or_else(|| "Has not run yet".into())
    }

    pub(super) fn schedule_ui(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let mut add = false;
        let count = self.schedules.len();
        let subtitle = if count == 0 {
            "Jobs that Windows starts by itself, even when ShredForge is closed".to_string()
        } else {
            format!(
                "{} · started by Windows, even when ShredForge is closed",
                plural(count as u64, "scheduled job", "scheduled jobs")
            )
        };
        Self::page_header(ui, "Schedule", &subtitle, |ui| {
            if widgets::primary_button(ui, &Icon::ADD.with("New schedule…"), true).clicked() {
                add = true;
            }
        });
        if self.schedules.is_empty() {
            widgets::card(ui, |ui| {
                ui.set_min_height((ui.available_height() - 40.0).max(300.0));
                widgets::empty_state(
                    ui,
                    Icon::CLOCK,
                    p.accent,
                    "Nothing is scheduled",
                    "Have the Recycle Bin shredded every week, the free space of a drive wiped every month, or a folder emptied for good every night. You choose what and when; every run leaves a report.",
                );
            });
        } else {
            let mut toggle: Option<usize> = None;
            let mut remove: Option<usize> = None;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height((ui.available_height() - 96.0).max(160.0))
                .show(ui, |ui| {
                    for (index, s) in self.schedules.iter().enumerate() {
                        let method = Method::resolve(&s.method, &self.settings.custom_passes)
                            .map(|m| m.name)
                            .unwrap_or_else(|_| s.method.clone());
                        let line = format!(
                            "{} · {} · {}",
                            s.when_label(),
                            method,
                            if s.enabled {
                                self.last_run(s)
                            } else {
                                "Switched off".to_string()
                            }
                        );
                        widgets::card(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), 42.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    let (rect, _) =
                                        ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                                    let icon = match s.what {
                                        What::RecycleBin => Icon::BIN,
                                        What::FreeSpace { .. } => Icon::BROOM,
                                        What::Contents { .. } => Icon::FOLDER,
                                    };
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        icon.glyph(),
                                        regular(19.0),
                                        if s.enabled { p.accent } else { p.faint },
                                    );
                                    let text_w = (ui.available_width() - 110.0).max(120.0);
                                    let (cell, _) =
                                        ui.allocate_exact_size(vec2(text_w, 42.0), Sense::hover());
                                    let (top, bottom) = cell.split_top_bottom_at_fraction(0.5);
                                    widgets::text_in(
                                        ui,
                                        top,
                                        &s.what_label(),
                                        semibold(14.5),
                                        if s.enabled { p.text } else { p.muted },
                                    );
                                    widgets::text_in(ui, bottom, &line, regular(12.5), p.muted);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if widgets::icon_button(
                                            ui,
                                            Icon::CLOSE,
                                            "Remove this schedule (nothing is shredded)",
                                        )
                                        .clicked()
                                        {
                                            remove = Some(index);
                                        }
                                        if widgets::toggle(ui, s.enabled, true)
                                            .on_hover_text(if s.enabled {
                                                "Switch this schedule off"
                                            } else {
                                                "Switch this schedule on"
                                            })
                                            .clicked()
                                        {
                                            toggle = Some(index);
                                        }
                                    });
                                },
                            );
                        });
                    }
                });
            ui.add_space(8.0);
            widgets::note(
                ui,
                Icon::INFO,
                p.info,
                "A scheduled job runs without asking, so only the Recycle Bin, free space and the contents of one folder can be scheduled, never a whole drive. The safety rules still apply, and every run leaves a report on the Reports page. The PC must be on and you must be signed in; a run that was missed starts as soon as possible.",
            );
            if let Some(i) = toggle {
                self.toggle_schedule(i);
            }
            if let Some(i) = remove {
                self.remove_schedule(i);
            }
        }
        if add {
            self.schedule_draft = Some(ScheduleDraft::default());
        }
    }

    fn save_schedules(&mut self) {
        if !self.demo {
            if let Err(e) = schedule::save(&self.app_dir, &self.schedules) {
                self.toast(e, true);
            }
        }
    }

    fn toggle_schedule(&mut self, index: usize) {
        let Some(s) = self.schedules.get(index).cloned() else {
            return;
        };
        let result = if self.demo {
            Ok(())
        } else if s.enabled {
            schedule::unregister(TASK_PREFIX, &s.id)
        } else {
            schedule::register(
                TASK_PREFIX,
                &s,
                &std::env::current_exe().unwrap_or_default(),
            )
        };
        match result {
            Ok(()) => {
                self.schedules[index].enabled = !s.enabled;
                self.save_schedules();
            }
            Err(e) => self.toast(e, true),
        }
    }

    fn remove_schedule(&mut self, index: usize) {
        let Some(s) = self.schedules.get(index).cloned() else {
            return;
        };
        let result = if self.demo {
            Ok(())
        } else {
            schedule::unregister(TASK_PREFIX, &s.id)
        };
        match result {
            Ok(()) => {
                self.schedules.remove(index);
                self.save_schedules();
                self.toast("Schedule removed. Nothing was shredded.", false);
            }
            Err(e) => self.toast(e, true),
        }
    }

    fn create_schedule(&mut self, draft: &ScheduleDraft) {
        let Some(what) = draft.what() else { return };
        let method = self.current_method();
        let mut s = Schedule::new(what, draft.when(), draft.hour, draft.minute, &method.id);
        let exe = std::env::current_exe().unwrap_or_default();
        s.exe = exe.to_string_lossy().into_owned();
        let result = if self.demo {
            Ok(())
        } else {
            schedule::register(TASK_PREFIX, &s, &exe)
        };
        match result {
            Ok(()) => {
                let text = format!(
                    "Scheduled: {}, {}.",
                    s.what_label(),
                    s.when_label().to_lowercase()
                );
                self.schedules.push(s);
                self.save_schedules();
                self.toast(
                    if self.demo {
                        "Demo mode: the schedule is only shown here; no task was created.".into()
                    } else {
                        text
                    },
                    false,
                );
            }
            Err(e) => self.toast(e, true),
        }
    }

    pub(super) fn schedule_dialog(&mut self, ctx: &egui::Context) {
        if self.picker.is_some() {
            return;
        }
        let Some(mut d) = self.schedule_draft.take() else {
            return;
        };
        let p = pal_ctx(ctx);
        let method = self.current_method();
        let volumes: Vec<char> = self
            .topo
            .volumes
            .iter()
            .filter(|v| {
                v.total > 0 && crate::safety::check_free_space_wipe(&self.topo, v.letter).is_ok()
            })
            .map(|v| v.letter)
            .collect();
        if d.kind == 1 && d.letter.is_none_or(|l| !volumes.contains(&l)) {
            d.letter = volumes.first().copied();
        }
        let needs_typing = self.settings.typed_confirmation && d.kind == 2;
        let (mut decision, mut change_method, mut pick_folder) = (None::<bool>, false, false);
        let modal = egui::Modal::new(egui::Id::new("new-schedule"))
            .frame(modal_frame(ctx, 22))
            .show(ctx, |ui| {
                ui.set_width(580.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(Icon::CLOCK.glyph()).size(20.0).color(p.accent));
                    ui.label(RichText::new("New schedule").font(semibold(19.0)));
                });
                ui.add(
                    egui::Label::new(
                        RichText::new("Windows starts the job by itself at the time you choose, even when ShredForge is closed.")
                            .color(p.muted),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                field(ui, "What", 36.0, |ui| {
                    if let Some(i) = widgets::segmented(
                        ui,
                        &["Recycle Bin", "Free space", "Contents of a folder"],
                        d.kind,
                    ) {
                        d.kind = i;
                        d.typed.clear();
                    }
                });
                match d.kind {
                    1 => field(ui, "Volume", 36.0, |ui| {
                        if volumes.is_empty() {
                            ui.label(
                                RichText::new("No volume whose free space can be wiped was found")
                                    .color(p.muted),
                            );
                        } else {
                            let names: Vec<String> =
                                volumes.iter().map(|l| format!("{l}:")).collect();
                            let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                            let current = d
                                .letter
                                .and_then(|l| volumes.iter().position(|v| *v == l))
                                .unwrap_or(0);
                            if let Some(i) = widgets::segmented(ui, &refs, current) {
                                d.letter = Some(volumes[i]);
                            }
                        }
                    }),
                    2 => {
                        field(ui, "Folder", 36.0, |ui| {
                            if widgets::ghost_button(ui, &Icon::FOLDER.with("Choose folder…"))
                                .clicked()
                            {
                                pick_folder = true;
                            }
                            match &d.folder {
                                Some(f) => {
                                    let (rect, _) = ui.allocate_exact_size(
                                        vec2(ui.available_width().max(40.0), 22.0),
                                        Sense::hover(),
                                    );
                                    widgets::text_in(
                                        ui,
                                        rect,
                                        &display_path(f),
                                        regular(13.5),
                                        p.text,
                                    );
                                }
                                None => {
                                    ui.label(RichText::new("No folder chosen yet").color(p.faint));
                                }
                            }
                        });
                        if let Some(why) = &d.refusal {
                            widgets::note(ui, Icon::SHIELD, p.danger, why);
                        }
                    }
                    _ => {}
                }
                field(ui, "When", 36.0, |ui| {
                    if let Some(i) =
                        widgets::segmented(ui, &["Every day", "Every week", "Every month"], d.when)
                    {
                        d.when = i;
                    }
                });
                match d.when {
                    1 => field(ui, "Day", 36.0, |ui| {
                        if let Some(i) = widgets::segmented(
                            ui,
                            &["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
                            d.weekday as usize,
                        ) {
                            d.weekday = i as u8;
                        }
                    }),
                    2 => field(ui, "Day of month", 30.0, |ui| {
                        ui.add(egui::DragValue::new(&mut d.monthday).range(1..=28).speed(0.1));
                        ui.label(
                            RichText::new("1 to 28, so it exists in every month")
                                .size(12.5)
                                .color(p.muted),
                        );
                    }),
                    _ => {}
                }
                field(ui, "Time", 30.0, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add(
                        egui::DragValue::new(&mut d.hour)
                            .range(0..=23)
                            .speed(0.1)
                            .custom_formatter(|v, _| format!("{:02}", v as u8)),
                    );
                    ui.label(":");
                    ui.add(
                        egui::DragValue::new(&mut d.minute)
                            .range(0..=59)
                            .speed(0.2)
                            .custom_formatter(|v, _| format!("{:02}", v as u8)),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("24-hour clock. A missed run starts as soon as possible")
                            .size(12.5)
                            .color(p.muted),
                    );
                });
                field(ui, "Algorithm", 26.0, |ui| {
                    ui.add(egui::Label::new(RichText::new(&method.name).size(13.5)).truncate());
                    if ui.link(RichText::new("Change…").size(13.0)).clicked() {
                        change_method = true;
                    }
                });
                ui.add_space(2.0);
                widgets::note(ui, Icon::WARNING, p.warn, &d.warning());
                let mut unlocked = true;
                if needs_typing {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Type SHRED to confirm this unattended job.")
                            .font(semibold(13.5)),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut d.typed)
                            .desired_width(200.0)
                            .hint_text(RichText::new("SHRED").color(p.faint))
                            .font(regular(15.0)),
                    );
                    unlocked = squash(&d.typed) == "SHRED";
                }
                ui.add_space(10.0);
                let ready = d.what().is_some() && unlocked;
                widgets::right_row(ui, 36.0, |ui| {
                    if widgets::primary_button(ui, "Create schedule", ready).clicked() {
                        decision = Some(true);
                    }
                    if widgets::ghost_button(ui, "Cancel").clicked() {
                        decision = Some(false);
                    }
                });
            });
        if modal.should_close() && decision.is_none() {
            decision = Some(false);
        }
        if pick_folder {
            if self.demo {
                d.folder = Some(PathBuf::from("D:\\Scans\\To destroy"));
                d.refusal = None;
            } else if let Some(folder) = rfd::FileDialog::new()
                .set_title("Folder whose contents are shredded on schedule")
                .pick_folder()
            {
                d.refusal = crate::jobs::contents_of(&self.guard, &folder)
                    .err()
                    .map(|e| e.to_string());
                d.folder = Some(folder);
                d.typed.clear();
            }
        }
        if change_method {
            self.picker = Some(PickTarget::Session);
        }
        match decision {
            Some(true) => self.create_schedule(&d),
            Some(false) => {}
            None => self.schedule_draft = Some(d),
        }
    }

    // ----------------------------------------------------------------------------------
    // The small drop window
    // ----------------------------------------------------------------------------------

    /// Switches between the full window and a small always-on-top drop target.
    pub(super) fn set_mini(&mut self, ctx: &egui::Context, mini: bool) {
        if self.mini == mini {
            return;
        }
        self.mini = mini;
        if mini {
            // Remember how the full window looked, to put it back afterwards.
            self.full_window = Some(ctx.input(|i| {
                (
                    i.screen_rect().size(),
                    i.viewport().maximized.unwrap_or(false),
                )
            }));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(240.0, 220.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(300.0, 260.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::AlwaysOnTop,
            ));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::Normal,
            ));
            let (size, maximized) = self
                .full_window
                .take()
                .unwrap_or((vec2(1280.0, 800.0), false));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(1000.0, 640.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(
                size.x.max(1000.0),
                size.y.max(640.0),
            )));
            if maximized {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }
    }

    /// The whole window in its small form: a target to drop files on.
    pub(super) fn mini_ui(&mut self, ctx: &egui::Context) {
        let p = pal_ctx(ctx);
        let (count, files, bytes, counting) = self.list_totals();
        let mut restore = false;
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                let area = ui.max_rect();
                ui.painter().rect_stroke(
                    area,
                    egui::CornerRadius::same(12),
                    if hovering {
                        egui::Stroke::new(3.0_f32, p.accent)
                    } else {
                        egui::Stroke::new(1.5_f32, p.accent.gamma_multiply(0.7))
                    },
                    egui::StrokeKind::Inside,
                );
                ui.vertical_centered(|ui| {
                    ui.add_space(((area.height() - 190.0) / 2.0).max(6.0));
                    ui.label(
                        RichText::new(Icon::SHRED.glyph())
                            .size(34.0)
                            .color(p.accent),
                    );
                    ui.label(
                        RichText::new(if hovering {
                            "Drop to add to the list"
                        } else {
                            "Drop files here"
                        })
                        .font(semibold(17.0)),
                    );
                    ui.label(
                        RichText::new(if count == 0 {
                            "They are added to the list.\nNothing is shredded until you confirm."
                                .to_string()
                        } else {
                            format!(
                                "{} in the list\n{}",
                                plural(count as u64, "item", "items"),
                                App::counts_line(files, bytes, counting)
                            )
                        })
                        .size(12.5)
                        .color(p.muted),
                    );
                    ui.add_space(6.0);
                    let label = if count == 0 {
                        "Back to the full window".to_string()
                    } else {
                        "Review and shred…".to_string()
                    };
                    let clicked = if count == 0 {
                        widgets::ghost_button(ui, &label).clicked()
                    } else {
                        widgets::primary_button(ui, &label, true).clicked()
                    };
                    if clicked {
                        restore = true;
                    }
                });
            });
        if restore {
            self.set_mini(ctx, false);
            self.tab = super::app::Tab::Shred;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_becomes_a_schedule_only_when_complete() {
        let mut d = ScheduleDraft::default();
        assert_eq!(d.what(), Some(What::RecycleBin));
        assert_eq!(d.when(), When::Weekly { day: 6 });
        d.kind = 1;
        assert_eq!(d.what(), None, "no volume chosen");
        d.letter = Some('E');
        assert_eq!(d.what(), Some(What::FreeSpace { letter: 'E' }));
        d.kind = 2;
        assert_eq!(d.what(), None, "no folder chosen");
        d.folder = Some("D:\\Scans".into());
        d.refusal = Some("Refused".into());
        assert_eq!(d.what(), None, "a refused folder cannot be scheduled");
        d.refusal = None;
        assert!(matches!(d.what(), Some(What::Contents { .. })));
        d.when = 2;
        d.monthday = 31;
        assert_eq!(d.when(), When::Monthly { day: 28 });
        d.when = 0;
        assert_eq!(d.when(), When::Daily);
        for kind in 0..3 {
            d.kind = kind;
            assert!(d.warning().contains("Every run"));
        }
    }
}
