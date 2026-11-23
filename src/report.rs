//! Erasure reports: one per job, kept as JSON for the History page and
//! exported as plain text or HTML.

use crate::shred::{ItemResult, ItemStatus};
use crate::util::{group_digits, html_escape, human_duration, human_size};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JobKind {
    #[default]
    Files,
    RecycleBin,
    FreeSpace,
    Volume,
    Disk,
    Image,
}

impl JobKind {
    pub fn label(self) -> &'static str {
        match self {
            JobKind::Files => "Files and folders",
            JobKind::RecycleBin => "Recycle Bin",
            JobKind::FreeSpace => "Free space",
            JobKind::Volume => "Volume wipe",
            JobKind::Disk => "Disk wipe",
            JobKind::Image => "Disk image wipe",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Outcome {
    #[default]
    Completed,
    /// Finished, but some items could not be shredded or verification failed.
    Problems,
    Cancelled,
    /// A safety rule stopped the whole job.
    Refused,
    Failed,
    DryRun,
}

impl Outcome {
    pub fn label(self) -> &'static str {
        match self {
            Outcome::Completed => "Completed",
            Outcome::Problems => "Completed with problems",
            Outcome::Cancelled => "Cancelled",
            Outcome::Refused => "Refused",
            Outcome::Failed => "Failed",
            Outcome::DryRun => "Dry run (nothing was changed)",
        }
    }
    /// The process exit code for this outcome.
    pub fn exit_code(self) -> i32 {
        match self {
            Outcome::Completed | Outcome::DryRun => 0,
            Outcome::Problems => 1,
            Outcome::Refused => 3,
            Outcome::Cancelled => 4,
            Outcome::Failed => 6,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub name: String,
    pub model: String,
    pub serial: String,
    pub bus: String,
    pub size: u64,
    pub media: String,
    /// The volumes that were on the device.
    pub volumes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub id: String,
    pub program: String,
    pub kind: JobKind,
    /// What the job was about, in a few words.
    pub title: String,
    pub started: String,
    pub finished: String,
    pub seconds: u64,
    pub method: String,
    pub passes: Vec<String>,
    pub outcome: Outcome,
    /// One sentence on verification.
    pub verification: String,
    pub verify_passed: Option<bool>,
    pub bytes_written: u64,
    pub files: u64,
    pub folders: u64,
    pub links: u64,
    pub streams: u64,
    pub problems: u64,
    pub items: Vec<ItemResult>,
    pub items_not_listed: u64,
    pub errors: Vec<String>,
    pub notes: Vec<String>,
    pub device: Option<DeviceInfo>,
    /// Files whose last pass was read back and matched / did not match.
    pub files_verified: u64,
    pub files_mismatched: u64,
    /// Files that had further names (hard links) elsewhere.
    pub hard_linked: u64,
    /// The schedule that started the job, if one did.
    pub schedule: String,
}

impl Report {
    pub fn new(kind: JobKind, title: &str) -> Report {
        let mut suffix = [0u8; 3];
        crate::method::os_random(&mut suffix);
        Report {
            id: format!(
                "{}-{:02x}{:02x}{:02x}",
                crate::sys::file_stamp(),
                suffix[0],
                suffix[1],
                suffix[2]
            ),
            program: format!("ShredForge {}", env!("CARGO_PKG_VERSION")),
            kind,
            title: title.to_string(),
            started: crate::sys::timestamp(),
            verification: "Not verified".into(),
            ..Default::default()
        }
    }

    /// The summary line shown in lists: `12 files · 1.4 GB written`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        match self.kind {
            JobKind::Files | JobKind::RecycleBin => {
                parts.push(crate::util::plural(self.files, "file", "files"));
                if self.folders > 0 {
                    parts.push(crate::util::plural(self.folders, "folder", "folders"));
                }
            }
            _ => {}
        }
        if self.outcome != Outcome::DryRun {
            parts.push(format!("{} written", human_size(self.bytes_written)));
        }
        if self.problems > 0 {
            parts.push(crate::util::plural(self.problems, "problem", "problems"));
        }
        parts.join(" · ")
    }

    /// The facts of the report as label/value pairs, in display order.
    pub fn facts(&self) -> Vec<(&'static str, String)> {
        let mut v = vec![
            ("Job", self.kind.label().to_string()),
            ("Target", self.title.clone()),
            ("Result", self.outcome.label().to_string()),
            ("Method", self.method.clone()),
            (
                "Passes",
                format!("{} ({})", self.passes.len(), fold_runs(&self.passes)),
            ),
            ("Verification", self.verification.clone()),
            ("Started", self.started.clone()),
            ("Finished", self.finished.clone()),
            ("Duration", human_duration(self.seconds)),
            (
                "Data written",
                format!(
                    "{} ({} bytes)",
                    human_size(self.bytes_written),
                    group_digits(self.bytes_written)
                ),
            ),
        ];
        if matches!(self.kind, JobKind::Files | JobKind::RecycleBin) {
            v.push(("Files", group_digits(self.files)));
            v.push(("Folders", group_digits(self.folders)));
            if self.links > 0 {
                v.push((
                    "Links removed (targets untouched)",
                    group_digits(self.links),
                ));
            }
            if self.streams > 0 {
                v.push(("Alternate data streams", group_digits(self.streams)));
            }
            if self.files_verified + self.files_mismatched > 0 {
                v.push((
                    "Files read back and matched",
                    format!(
                        "{} of {}",
                        group_digits(self.files_verified),
                        group_digits(self.files_verified + self.files_mismatched)
                    ),
                ));
            }
            if self.hard_linked > 0 {
                v.push((
                    "Files with other names (hard links)",
                    group_digits(self.hard_linked),
                ));
            }
            v.push(("Problems", group_digits(self.problems)));
        }
        if let Some(d) = &self.device {
            v.push(("Device", d.name.clone()));
            if !d.model.is_empty() {
                v.push(("Model", d.model.clone()));
            }
            if !d.serial.is_empty() {
                v.push(("Serial number", d.serial.clone()));
            }
            if !d.bus.is_empty() {
                v.push(("Connection", d.bus.clone()));
            }
            v.push((
                "Capacity",
                format!("{} ({} bytes)", human_size(d.size), group_digits(d.size)),
            ));
            v.push(("Storage type", d.media.clone()));
            if !d.volumes.is_empty() {
                v.push(("Volumes on it", d.volumes.join(", ")));
            }
        }
        if !self.schedule.is_empty() {
            v.push(("Started by schedule", self.schedule.clone()));
        }
        v.push(("Report id", self.id.clone()));
        v.push(("Program", self.program.clone()));
        v
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str("ShredForge erasure report\r\n");
        out.push_str("=========================\r\n\r\n");
        let facts = self.facts();
        let width = facts.iter().map(|f| f.0.len()).max().unwrap_or(0);
        for (k, v) in &facts {
            out.push_str(&format!("{k:<width$}  {v}\r\n"));
        }
        if !self.notes.is_empty() {
            out.push_str("\r\nNotes\r\n-----\r\n");
            for n in &self.notes {
                out.push_str(&format!("- {n}\r\n"));
            }
        }
        if !self.errors.is_empty() {
            out.push_str("\r\nErrors\r\n------\r\n");
            for e in &self.errors {
                out.push_str(&format!("- {e}\r\n"));
            }
        }
        if !self.items.is_empty() {
            out.push_str("\r\nItems\r\n-----\r\n");
            for i in &self.items {
                out.push_str(&format!(
                    "[{}] {}{}{}\r\n",
                    i.status.label(),
                    i.path,
                    if i.size > 0 {
                        format!("  ({})", human_size(i.size))
                    } else {
                        String::new()
                    },
                    if i.detail.is_empty() {
                        String::new()
                    } else {
                        format!("  - {}", i.detail)
                    }
                ));
            }
            if self.items_not_listed > 0 {
                out.push_str(&format!(
                    "... and {} more items handled without problems.\r\n",
                    group_digits(self.items_not_listed)
                ));
            }
        }
        out
    }

    pub fn to_html(&self) -> String {
        let good = matches!(self.outcome, Outcome::Completed | Outcome::DryRun);
        let mut h = String::new();
        h.push_str("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n");
        h.push_str(&format!(
            "<title>ShredForge erasure report {}</title>\n",
            html_escape(&self.id)
        ));
        h.push_str(
            "<style>
body{font:15px/1.5 'Segoe UI',system-ui,sans-serif;color:#1c1917;background:#f6f4f3;margin:0;padding:32px}
main{max-width:920px;margin:0 auto;background:#fff;border:1px solid #e4dedb;border-radius:14px;padding:28px 32px}
h1{font-size:22px;margin:0 0 4px} h2{font-size:16px;margin:26px 0 8px}
.sub{color:#78716c;margin:0 0 18px}
.pill{display:inline-block;padding:3px 12px;border-radius:12px;font-weight:600;font-size:13px}
.ok{background:#dcf5e7;color:#0f6b3c}.bad{background:#fde3e3;color:#a61b1b}
table{border-collapse:collapse;width:100%} td,th{text-align:left;padding:6px 10px;border-bottom:1px solid #eee7e3;vertical-align:top}
th{color:#78716c;font-weight:600;white-space:nowrap} td.path{word-break:break-all}
li{margin:3px 0} .foot{color:#a8a29e;font-size:12.5px;margin-top:24px}
</style></head><body><main>\n",
        );
        h.push_str("<h1>Erasure report</h1>\n");
        h.push_str(&format!(
            "<p class=\"sub\">{} · {}</p>\n<p><span class=\"pill {}\">{}</span></p>\n",
            html_escape(self.kind.label()),
            html_escape(&self.title),
            if good { "ok" } else { "bad" },
            html_escape(self.outcome.label())
        ));
        h.push_str("<table>\n");
        for (k, v) in self.facts() {
            h.push_str(&format!(
                "<tr><th>{}</th><td>{}</td></tr>\n",
                html_escape(k),
                html_escape(&v)
            ));
        }
        h.push_str("</table>\n");
        for (title, list) in [("Notes", &self.notes), ("Errors", &self.errors)] {
            if !list.is_empty() {
                h.push_str(&format!("<h2>{title}</h2>\n<ul>\n"));
                for n in list {
                    h.push_str(&format!("<li>{}</li>\n", html_escape(n)));
                }
                h.push_str("</ul>\n");
            }
        }
        if !self.items.is_empty() {
            h.push_str("<h2>Items</h2>\n<table>\n<tr><th>Result</th><th>Item</th><th>Size</th><th>Details</th></tr>\n");
            for i in &self.items {
                h.push_str(&format!(
                    "<tr><td>{}</td><td class=\"path\">{}</td><td>{}</td><td>{}</td></tr>\n",
                    html_escape(i.status.label()),
                    html_escape(&i.path),
                    if i.size > 0 {
                        human_size(i.size)
                    } else {
                        String::new()
                    },
                    html_escape(&i.detail)
                ));
            }
            h.push_str("</table>\n");
            if self.items_not_listed > 0 {
                h.push_str(&format!(
                    "<p>… and {} more items handled without problems.</p>\n",
                    group_digits(self.items_not_listed)
                ));
            }
        }
        h.push_str(&format!(
            "<p class=\"foot\">Created by {}. This report states what the program did; see “How it works” for what overwriting can and cannot guarantee on each kind of drive.</p>\n",
            html_escape(&self.program)
        ));
        h.push_str("</main></body></html>\n");
        h
    }

    /// Saves the report into `dir` as JSON (for History) and as text, plus
    /// HTML when asked. Returns the path of the text file.
    pub fn save(&self, dir: &Path, html: bool) -> Result<PathBuf, String> {
        if crate::core::is_demo() {
            return Err("Demo mode: reports are not saved.".into());
        }
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let base = dir.join(&self.id);
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(base.with_extension("json"), json).map_err(|e| e.to_string())?;
        let txt = base.with_extension("txt");
        std::fs::write(&txt, self.to_text()).map_err(|e| e.to_string())?;
        if html {
            std::fs::write(base.with_extension("html"), self.to_html())
                .map_err(|e| e.to_string())?;
        }
        Ok(txt)
    }

    /// Writes the report to one chosen file; `.html`/`.htm` gives HTML, `.json`
    /// JSON, anything else plain text.
    pub fn export(&self, path: &Path) -> Result<(), String> {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let body = match ext.as_str() {
            "html" | "htm" => self.to_html(),
            "json" => serde_json::to_string_pretty(self).map_err(|e| e.to_string())?,
            _ => self.to_text(),
        };
        std::fs::write(path, body).map_err(|e| format!("Could not write the report: {e}"))
    }

    /// How many items had a given status.
    pub fn count(&self, status: ItemStatus) -> usize {
        self.items.iter().filter(|i| i.status == status).count()
    }
}

/// `random, random, random, random, 55` -> `random x4, 55`
fn fold_runs(labels: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < labels.len() {
        let mut n = 1;
        while i + n < labels.len() && labels[i + n] == labels[i] {
            n += 1;
        }
        if n >= 4 {
            out.push(format!("{} x{n}", labels[i]));
        } else {
            out.extend(std::iter::repeat_n(labels[i].clone(), n));
        }
        i += n;
    }
    out.join(", ")
}

/// All saved reports, newest first.
pub fn load_all(dir: &Path) -> Vec<Report> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list: Vec<Report> = rd
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| serde_json::from_str(&t).ok())
        .collect();
    list.sort_by(|a, b| b.id.cmp(&a.id));
    list
}

/// Removes one saved report (all its formats).
pub fn delete(dir: &Path, id: &str) {
    if crate::core::is_demo() || id.is_empty() || id.contains(['\\', '/', '.']) {
        return;
    }
    for ext in ["json", "txt", "html"] {
        let _ = std::fs::remove_file(dir.join(id).with_extension(ext));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shred::ItemKind;

    fn sample() -> Report {
        let mut r = Report::new(JobKind::Files, "2 files and 1 folder");
        r.finished = "2026-01-31 10:00:09".into();
        r.seconds = 9;
        r.method = "3 passes: zeros, ones, random".into();
        r.passes = vec!["zeros".into(), "ones".into(), "random".into()];
        r.outcome = Outcome::Problems;
        r.bytes_written = 3 * 1024 * 1024;
        r.files = 2;
        r.folders = 1;
        r.problems = 1;
        r.items = vec![
            ItemResult {
                path: "E:\\Old\\<plan> & notes.txt".into(),
                kind: ItemKind::File,
                size: 2048,
                status: ItemStatus::Shredded,
                detail: String::new(),
            },
            ItemResult {
                path: "E:\\Old\\busy.db".into(),
                kind: ItemKind::File,
                size: 10,
                status: ItemStatus::InUse,
                detail: "Open in another program.".into(),
            },
        ];
        r.notes = vec!["A note.".into()];
        r.device = Some(DeviceInfo {
            name: "Disk 2".into(),
            model: "Example Model".into(),
            serial: "SN-TEST-0001".into(),
            bus: "SATA".into(),
            size: 1 << 40,
            media: "HDD".into(),
            volumes: vec!["E:".into()],
        });
        r
    }

    #[test]
    fn text_and_html_hold_the_facts() {
        let r = sample();
        let text = r.to_text();
        for needle in [
            "ShredForge erasure report",
            "Completed with problems",
            "3 (zeros, ones, random)",
            "3.00 MB (3,145,728 bytes)",
            "SN-TEST-0001",
            "[In use] E:\\Old\\busy.db",
            "- A note.",
        ] {
            assert!(text.contains(needle), "missing {needle:?} in\n{text}");
        }
        let html = r.to_html();
        assert!(
            html.contains("&lt;plan&gt; &amp; notes.txt"),
            "paths are escaped"
        );
        assert!(html.contains("class=\"pill bad\""));
        assert!(html.contains("Example Model"));
        assert_eq!(
            r.summary(),
            "2 files · 1 folder · 3.00 MB written · 1 problem"
        );
        assert_eq!(r.count(ItemStatus::InUse), 1);
        let labels: Vec<String> = ["random"; 5].iter().map(|s| s.to_string()).collect();
        assert_eq!(fold_runs(&labels), "random x5");
        assert_eq!(fold_runs(&labels[..2]), "random, random");
    }

    #[test]
    fn save_load_export_delete() {
        let dir =
            std::env::temp_dir().join(format!("shredforge-report-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut a = sample();
        a.id = "20260101-000000-aaaaaa".into();
        let mut b = sample();
        b.id = "20260202-000000-bbbbbb".into();
        let txt = a.save(&dir, true).unwrap();
        b.save(&dir, false).unwrap();
        assert!(txt.exists() && dir.join("20260101-000000-aaaaaa.html").exists());
        assert!(!dir.join("20260202-000000-bbbbbb.html").exists());
        std::fs::write(dir.join("broken.json"), "{{{").unwrap();
        let all = load_all(&dir);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], b, "newest first, round-trips exactly");
        let out = dir.join("export.htm");
        a.export(&out).unwrap();
        assert!(std::fs::read_to_string(&out)
            .unwrap()
            .starts_with("<!doctype html>"));
        delete(&dir, &a.id);
        delete(&dir, "..\\escape");
        assert_eq!(load_all(&dir).len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exit_codes() {
        assert_eq!(Outcome::Completed.exit_code(), 0);
        assert_eq!(Outcome::DryRun.exit_code(), 0);
        assert_eq!(Outcome::Problems.exit_code(), 1);
        assert_eq!(Outcome::Refused.exit_code(), 3);
        assert_eq!(Outcome::Cancelled.exit_code(), 4);
        assert_eq!(Outcome::Failed.exit_code(), 6);
    }
}
