//! One entry point for every kind of job. The window and the command line
//! both come through here, so the safety checks and the report are the same
//! whoever asked.

use crate::core::{guard_write, Control, Fail, Progress, Verify};
use crate::device::{wipe_device, BlockDevice, ImageDevice};
use crate::drives::{Media, Topology};
use crate::freespace::{wipe_free_space, FreeSpaceOptions};
use crate::method::Method;
use crate::report::{DeviceInfo, JobKind, Outcome, Report};
use crate::safety::{self, Guard};
use crate::shred::{shred_paths, ShredOptions};
use crate::util::{display_path, human_size, plural};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    /// Files and folders.
    Files(Vec<PathBuf>),
    /// Everything in the current user's Recycle Bin.
    RecycleBin,
    /// The free space of a volume.
    FreeSpace { letter: char, small_files: bool },
    /// A whole volume, overwritten raw.
    Volume { letter: char },
    /// A whole physical disk, overwritten raw.
    Disk { number: u32 },
    /// A disk image file, overwritten like a device (its size is kept).
    Image { path: PathBuf },
}

#[derive(Clone, Debug)]
pub struct JobOptions {
    pub method: Method,
    pub verify_files: bool,
    pub verify_devices: Verify,
    pub rename_rounds: u8,
    pub dry_run: bool,
}

impl JobOptions {
    pub fn new(method: Method) -> JobOptions {
        JobOptions {
            method,
            verify_files: false,
            verify_devices: Verify::Sample,
            rename_rounds: 3,
            dry_run: false,
        }
    }

    /// Verification for files: asked for, or required by the method.
    pub fn files_verified(&self) -> bool {
        self.verify_files || self.method.verify
    }

    /// Verification for devices: at least samples when the method requires it.
    pub fn device_verify(&self) -> Verify {
        if self.method.verify && self.verify_devices == Verify::None {
            Verify::Sample
        } else {
            self.verify_devices
        }
    }
}

pub const SSD_FILE_NOTE: &str = "This is flash storage (SSD, USB stick or memory card). Flash drives move data around internally (wear levelling), so overwriting a file cannot guarantee that every old copy of its data is gone. For certainty, keep the drive encrypted, or erase the whole drive with the manufacturer's secure erase.";
pub const SSD_DEVICE_NOTE: &str = "This is flash storage. Every address the drive shows to Windows was overwritten, but an SSD keeps spare areas that no program can reach. To retire an SSD, use the manufacturer's secure erase (or the firmware's sanitize command), or encrypt the whole drive first and then wipe it.";

impl Job {
    pub fn kind(&self) -> JobKind {
        match self {
            Job::Files(_) => JobKind::Files,
            Job::RecycleBin => JobKind::RecycleBin,
            Job::FreeSpace { .. } => JobKind::FreeSpace,
            Job::Volume { .. } => JobKind::Volume,
            Job::Disk { .. } => JobKind::Disk,
            Job::Image { .. } => JobKind::Image,
        }
    }

    /// Raw access to volumes and disks needs administrator rights.
    pub fn needs_admin(&self) -> bool {
        matches!(self, Job::Volume { .. } | Job::Disk { .. })
    }

    pub fn title(&self, topo: &Topology) -> String {
        match self {
            Job::Files(paths) if paths.len() == 1 => display_path(&paths[0]),
            Job::Files(paths) => format!("{} chosen", plural(paths.len() as u64, "item", "items")),
            Job::RecycleBin => "Recycle Bin".into(),
            Job::FreeSpace { letter, .. } => format!("Free space on {letter}:"),
            Job::Volume { letter } => topo
                .volume(*letter)
                .map(|v| format!("Volume {}", v.title()))
                .unwrap_or_else(|| format!("Volume {letter}:")),
            Job::Disk { number } => topo
                .disk(*number)
                .map(|d| d.title())
                .unwrap_or_else(|| format!("Disk {number}")),
            Job::Image { path } => display_path(path),
        }
    }
}

fn media_text(m: Media) -> String {
    match m {
        Media::Hdd => "Hard disk drive (HDD)".into(),
        Media::Ssd => "Solid-state drive (SSD)".into(),
        Media::Flash => "Flash (USB stick or memory card)".into(),
        Media::Unknown => "Unknown".into(),
    }
}

fn apply_fail(report: &mut Report, fail: Fail) {
    match fail {
        Fail::Cancelled => report.outcome = Outcome::Cancelled,
        Fail::Refused(m) => {
            report.outcome = Outcome::Refused;
            report.errors.push(m);
        }
        Fail::Error(m) => {
            report.outcome = Outcome::Failed;
            report.errors.push(m);
        }
    }
}

fn run_files(
    paths: &[PathBuf],
    guard: &Guard,
    topo: &Topology,
    opts: &JobOptions,
    ctl: &Control,
    progress: &mut dyn FnMut(&Progress),
    report: &mut Report,
) {
    let shred_opts = ShredOptions {
        method: opts.method.clone(),
        verify: opts.files_verified(),
        rename_rounds: opts.rename_rounds,
        dry_run: opts.dry_run,
    };
    match shred_paths(guard, paths, &shred_opts, ctl, progress) {
        Ok(s) => {
            report.files = s.files;
            report.folders = s.folders;
            report.links = s.links;
            report.streams = s.streams;
            report.problems = s.problems;
            report.bytes_written = s.bytes_written;
            report.items_not_listed = s.items_not_listed;
            if shred_opts.verify && !opts.dry_run {
                report.verification = format!(
                    "Every file was read back after the last pass: {} checked",
                    human_size(s.bytes_verified)
                );
                report.verify_passed = Some(s.bytes_mismatched == 0);
            }
            let nothing_done = s.files + s.folders + s.links == 0;
            let all_refused = s.problems > 0
                && s.items
                    .iter()
                    .filter(|i| i.status.is_problem())
                    .all(|i| i.status == crate::shred::ItemStatus::Refused);
            report.outcome = if nothing_done && all_refused {
                // Everything asked for is protected: say so loudly.
                Outcome::Refused
            } else if opts.dry_run {
                Outcome::DryRun
            } else if s.cancelled {
                Outcome::Cancelled
            } else if s.problems > 0 {
                Outcome::Problems
            } else {
                Outcome::Completed
            };
            if paths.iter().any(|p| topo.media_of(p).is_flash()) && s.files > 0 {
                report.notes.push(SSD_FILE_NOTE.into());
            }
            report.items = s.items;
        }
        Err(f) => apply_fail(report, f),
    }
}

fn run_device(
    dev: &mut dyn BlockDevice,
    name: &str,
    opts: &JobOptions,
    ctl: &Control,
    progress: &mut dyn FnMut(&Progress),
    report: &mut Report,
) {
    match wipe_device(dev, name, &opts.method, opts.device_verify(), ctl, progress) {
        Ok(out) => {
            report.bytes_written = out.bytes_written;
            report.verification = out.verify.describe();
            if out.verify.mode != Verify::None {
                report.verify_passed = Some(out.verify.passed());
            }
            report.problems = out.errors.len() as u64;
            report.outcome = if out.bytes_failed > 0 || report.verify_passed == Some(false) {
                Outcome::Problems
            } else {
                Outcome::Completed
            };
            if out.bytes_failed > 0 {
                report.notes.push(format!(
                    "{} could not be overwritten (bad sectors). Data in those sectors may survive; physical destruction is the only sure way for a failing drive.",
                    human_size(out.bytes_failed)
                ));
            }
            report.errors.extend(out.errors);
        }
        Err(f) => apply_fail(report, f),
    }
}

/// Runs a job against the real machine and returns its report. Never panics
/// on refusals or errors: they are in the report.
pub fn run(
    job: &Job,
    opts: &JobOptions,
    ctl: &Control,
    progress: &mut dyn FnMut(&Progress),
) -> Report {
    let topo = Topology::real();
    run_with(job, opts, &Guard::real(), &topo, ctl, progress)
}

/// Like [`run`], with the protected places and the drive layout passed in.
pub fn run_with(
    job: &Job,
    opts: &JobOptions,
    guard: &Guard,
    topo: &Topology,
    ctl: &Control,
    progress: &mut dyn FnMut(&Progress),
) -> Report {
    let started = Instant::now();
    let mut report = Report::new(job.kind(), &job.title(topo));
    report.method = opts.method.name.clone();
    report.passes = opts.method.passes.iter().map(|p| p.label()).collect();
    if !opts.dry_run {
        if let Err(f) = guard_write() {
            apply_fail(&mut report, f);
            report.finished = crate::sys::timestamp();
            return report;
        }
    }

    match job {
        Job::Files(paths) => run_files(paths, guard, topo, opts, ctl, progress, &mut report),
        Job::RecycleBin => {
            let items = crate::recycle::list(topo);
            let paths: Vec<PathBuf> = items.iter().flat_map(|i| i.paths()).collect();
            report.title = format!(
                "Recycle Bin: {}",
                plural(items.len() as u64, "deleted item", "deleted items")
            );
            run_files(&paths, guard, topo, opts, ctl, progress, &mut report);
            if !opts.dry_run {
                crate::recycle::refresh_icon();
            }
        }
        Job::FreeSpace {
            letter,
            small_files,
        } => match safety::check_free_space_wipe(topo, *letter) {
            Err(f) => apply_fail(&mut report, f),
            Ok(v) => {
                let root = PathBuf::from(format!("{}:\\", v.letter));
                let fs_opts = FreeSpaceOptions {
                    method: opts.method.clone(),
                    small_files: *small_files,
                    quota: None,
                    small_file_limit: None,
                    dry_run: opts.dry_run,
                };
                match wipe_free_space(&root, &fs_opts, ctl, progress) {
                    Ok(out) => {
                        report.bytes_written = out.bytes_written;
                        report.outcome = if opts.dry_run {
                            Outcome::DryRun
                        } else if out.cancelled {
                            Outcome::Cancelled
                        } else if !out.errors.is_empty() {
                            Outcome::Problems
                        } else {
                            Outcome::Completed
                        };
                        report.notes.push(if opts.dry_run {
                            format!("{} of free space would be filled and released.", human_size(out.bytes_filled))
                        } else {
                            format!(
                                "{} of free space was filled and released again{}.",
                                human_size(out.bytes_filled),
                                if out.small_files > 0 {
                                    format!(
                                        ", and {} tiny files were created to reuse free file-table records",
                                        crate::util::group_digits(out.small_files)
                                    )
                                } else {
                                    String::new()
                                }
                            )
                        });
                        if v.media.is_flash() {
                            report.notes.push(format!(
                                "{} Where the drive supports TRIM, Windows \"Optimise drives\" tells it to discard free space, which is the better tool on an SSD.",
                                SSD_FILE_NOTE
                            ));
                        }
                        report.problems = out.errors.len() as u64;
                        report.errors.extend(out.errors);
                    }
                    Err(f) => apply_fail(&mut report, f),
                }
            }
        },
        Job::Volume { letter } => match safety::check_volume_wipe(topo, *letter) {
            Err(f) => apply_fail(&mut report, f),
            Ok(v) => {
                let disk = v.disks.first().and_then(|n| topo.disk(*n));
                report.device = Some(DeviceInfo {
                    name: format!("Volume {}", v.title()),
                    model: disk.map(|d| d.model.clone()).unwrap_or_default(),
                    serial: disk.map(|d| d.serial.clone()).unwrap_or_default(),
                    bus: disk.map(|d| d.bus.clone()).unwrap_or_default(),
                    size: v.total,
                    media: media_text(v.media),
                    volumes: vec![format!("{}:", v.letter)],
                });
                if v.media.is_flash() {
                    report.notes.push(SSD_DEVICE_NOTE.into());
                }
                if opts.dry_run {
                    report.outcome = Outcome::DryRun;
                    report.notes.push(format!(
                        "Volume {} ({}) would be locked, dismounted and overwritten completely.",
                        v.title(),
                        human_size(v.total)
                    ));
                } else {
                    match crate::raw::RawDevice::open_volume(v.letter) {
                        Ok(mut dev) => {
                            let name = format!("Volume {}", v.title());
                            run_device(&mut dev, &name, opts, ctl, progress, &mut report);
                            dev.finish();
                            if report.outcome == Outcome::Completed {
                                report.notes.push(
                                    "The volume has no file system any more. Format it in Windows before using it again.".into(),
                                );
                            }
                        }
                        Err(f) => apply_fail(&mut report, f),
                    }
                }
            }
        },
        Job::Disk { number } => match safety::check_disk_wipe(topo, *number) {
            Err(f) => apply_fail(&mut report, f),
            Ok(d) => {
                let volumes: Vec<String> = topo
                    .volumes_on_disk(*number)
                    .iter()
                    .map(|v| v.title())
                    .collect();
                report.device = Some(DeviceInfo {
                    name: format!("Disk {}", d.number),
                    model: d.model.clone(),
                    serial: d.serial.clone(),
                    bus: d.bus.clone(),
                    size: d.size,
                    media: media_text(d.media),
                    volumes: volumes.clone(),
                });
                if d.media.is_flash() {
                    report.notes.push(SSD_DEVICE_NOTE.into());
                }
                if opts.dry_run {
                    report.outcome = Outcome::DryRun;
                    report.notes.push(format!(
                        "{} ({}) would be overwritten completely, including {}.",
                        d.title(),
                        human_size(d.size),
                        if volumes.is_empty() {
                            "its partition table".to_string()
                        } else {
                            format!("the volumes {}", volumes.join(", "))
                        }
                    ));
                } else {
                    match crate::raw::RawDevice::open_disk(d.number) {
                        Ok(mut dev) => {
                            let name = d.title();
                            run_device(&mut dev, &name, opts, ctl, progress, &mut report);
                            dev.finish();
                            if report.outcome == Outcome::Completed {
                                report.notes.push(
                                    "The disk is now uninitialised. Initialise it in Windows Disk Management before using it again.".into(),
                                );
                            }
                        }
                        Err(f) => apply_fail(&mut report, f),
                    }
                }
            }
        },
        Job::Image { path } => {
            let abs = std::path::absolute(path).unwrap_or_else(|_| path.clone());
            match guard.check_path(&abs) {
                Err(f) => apply_fail(&mut report, f),
                Ok(()) => match std::fs::metadata(crate::util::long_path(&abs)) {
                    Err(e) => apply_fail(&mut report, Fail::Error(crate::core::io_message(&e))),
                    Ok(m) if !m.is_file() => apply_fail(
                        &mut report,
                        Fail::Refused("Refused: not a disk image file.".into()),
                    ),
                    Ok(m) => {
                        report.device = Some(DeviceInfo {
                            name: display_path(&abs),
                            size: m.len(),
                            media: "Disk image file".into(),
                            ..Default::default()
                        });
                        if opts.dry_run {
                            report.outcome = Outcome::DryRun;
                            report.notes.push(format!(
                                "The image ({}) would be overwritten completely; the file itself stays.",
                                human_size(m.len())
                            ));
                        } else {
                            match ImageDevice::open(&crate::util::long_path(&abs)) {
                                Ok(mut dev) => {
                                    let name = display_path(&abs);
                                    run_device(&mut dev, &name, opts, ctl, progress, &mut report);
                                }
                                Err(e) => apply_fail(
                                    &mut report,
                                    Fail::Error(crate::core::io_message(&e)),
                                ),
                            }
                        }
                    }
                },
            }
        }
    }
    if report.verify_passed == Some(false) && report.outcome == Outcome::Completed {
        report.outcome = Outcome::Problems;
    }
    report.finished = crate::sys::timestamp();
    report.seconds = started.elapsed().as_secs();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drives::test_topology;
    use crate::safety::GuardPaths;

    fn opts(method: &str) -> JobOptions {
        JobOptions::new(Method::resolve(method, "").unwrap())
    }

    fn go(job: &Job, o: &JobOptions) -> Report {
        run_with(
            job,
            o,
            &Guard::new(&GuardPaths::default()),
            &test_topology(),
            &Control::new(),
            &mut |_| {},
        )
    }

    /// The engine refuses protected volumes and disks whatever the caller
    /// checked, and it does so before anything is opened.
    #[test]
    fn protected_volumes_and_disks_are_refused_by_the_engine() {
        for job in [
            Job::Volume { letter: 'C' },
            Job::Volume { letter: 'D' },
            Job::Volume { letter: 'Q' },
            Job::Disk { number: 0 },
            Job::Disk { number: 1 },
            Job::Disk { number: 42 },
            Job::FreeSpace {
                letter: 'N',
                small_files: true,
            },
        ] {
            let r = go(&job, &opts("zero"));
            assert_eq!(r.outcome, Outcome::Refused, "{job:?}");
            assert!(r.errors[0].starts_with("Refused"), "{:?}", r.errors);
            assert_eq!(r.bytes_written, 0);
            // A dry run is refused the same way.
            let mut dry = opts("zero");
            dry.dry_run = true;
            assert_eq!(go(&job, &dry).outcome, Outcome::Refused, "{job:?}");
        }
    }

    #[test]
    fn dry_runs_of_allowed_devices_describe_and_touch_nothing() {
        let mut o = opts("dod");
        o.dry_run = true;
        let r = go(&Job::Disk { number: 2 }, &o);
        assert_eq!(r.outcome, Outcome::DryRun);
        let d = r.device.as_ref().unwrap();
        assert_eq!(
            (d.model.as_str(), d.serial.as_str()),
            ("Test HDD B", "TEST0002")
        );
        assert_eq!(d.volumes, ["VolE (E:)"]);
        assert!(r.notes[0].contains("would be overwritten"));
        assert_eq!(r.passes, ["zeros", "ones", "random"]);
        let r = go(&Job::Volume { letter: 'F' }, &o);
        assert_eq!(r.outcome, Outcome::DryRun);
        assert!(
            r.notes.iter().any(|n| n.contains("flash storage")),
            "flash note on a USB stick"
        );
    }

    #[test]
    fn image_job_wipes_verifies_and_reports() {
        let dir = std::env::temp_dir().join(format!("shredforge-job-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = dir.join("stick.img");
        let secret = b"CUSTOMER-DATABASE-EXPORT";
        let data: Vec<u8> = secret
            .iter()
            .copied()
            .cycle()
            .take(2 * 1024 * 1024)
            .collect();
        std::fs::write(&img, &data).unwrap();

        let mut o = opts("nist-clear");
        o.verify_devices = Verify::None;
        assert_eq!(
            o.device_verify(),
            Verify::Sample,
            "the method demands verification"
        );
        o.verify_devices = Verify::Full;
        let r = go(&Job::Image { path: img.clone() }, &o);
        assert_eq!(r.outcome, Outcome::Completed, "{:?}", r.errors);
        assert_eq!(r.verify_passed, Some(true));
        assert!(r.verification.starts_with("Passed"));
        assert_eq!(r.bytes_written, data.len() as u64);
        let after = std::fs::read(&img).unwrap();
        assert_eq!(after.len(), data.len());
        assert!(after.iter().all(|b| *b == 0));

        // A folder is not an image; a protected path is refused.
        assert_eq!(
            go(&Job::Image { path: dir.clone() }, &o).outcome,
            Outcome::Refused
        );
        let guard = Guard::new(&GuardPaths {
            windows: Some(dir.clone()),
            ..Default::default()
        });
        std::fs::write(&img, &data).unwrap();
        let r = run_with(
            &Job::Image { path: img.clone() },
            &o,
            &guard,
            &test_topology(),
            &Control::new(),
            &mut |_| {},
        );
        assert_eq!(r.outcome, Outcome::Refused);
        assert_eq!(std::fs::read(&img).unwrap(), data, "untouched");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn file_job_fills_the_report() {
        let dir = std::env::temp_dir().join(format!("shredforge-job-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Folder")).unwrap();
        std::fs::write(dir.join("Folder").join("a.txt"), vec![5u8; 3000]).unwrap();
        std::fs::write(dir.join("b.txt"), vec![5u8; 1000]).unwrap();
        let job = Job::Files(vec![
            dir.join("Folder"),
            dir.join("b.txt"),
            PathBuf::from("C:\\"),
        ]);
        assert_eq!(job.title(&test_topology()), "3 items chosen");
        let r = go(&job, &opts("hmg-enhanced"));
        assert_eq!(r.outcome, Outcome::Problems, "the drive root was refused");
        assert_eq!((r.files, r.folders, r.problems), (2, 1, 1));
        assert_eq!(r.bytes_written, 4000 * 3);
        assert_eq!(r.verify_passed, Some(true), "the method verifies by itself");
        assert!(r.to_text().contains("[Refused] C:\\"));
        assert!(!dir.join("Folder").exists() && !dir.join("b.txt").exists());
        assert!(!r.finished.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn admin_is_needed_only_for_raw_access() {
        assert!(Job::Volume { letter: 'E' }.needs_admin());
        assert!(Job::Disk { number: 2 }.needs_admin());
        assert!(!Job::Files(vec![]).needs_admin());
        assert!(!Job::RecycleBin.needs_admin());
        assert!(!Job::FreeSpace {
            letter: 'E',
            small_files: true
        }
        .needs_admin());
    }
}
