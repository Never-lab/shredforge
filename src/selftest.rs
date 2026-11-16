//! `--selftest`: an end-to-end run against files, a folder tree and a disk
//! image that the test creates itself inside the temp folder. Nothing outside
//! that folder is written; real volumes and disks are only ever asked about in
//! dry-run mode, to show that the refusals hold.

use crate::core::{Control, Verify};
use crate::device::{device_contains, ImageDevice};
use crate::drives::Topology;
use crate::freespace::{has_leftovers, wipe_free_space, FreeSpaceOptions};
use crate::jobs::{run_with, Job, JobOptions};
use crate::method::Method;
use crate::report::Outcome;
use crate::safety::Guard;
use crate::shred::{list_streams, overwrite_in_place, ItemStatus, ShredOptions};
use crate::util::long_path;
use std::path::{Path, PathBuf};

const SECRET: &[u8] = b"SHREDFORGE-SELFTEST-SECRET-0123456789";

fn secret(len: usize) -> Vec<u8> {
    SECRET.iter().copied().cycle().take(len).collect()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn check(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("FAILED: {what}"))
    }
}

/// Runs every stage and returns the log, or the first failure.
pub fn run() -> Result<Vec<String>, String> {
    let base = std::env::temp_dir().join(format!("shredforge-selftest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(long_path(&base));
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let result = stages(&base);
    let _ = std::fs::remove_dir_all(long_path(&base));
    let mut log = result?;
    check(!base.exists(), "the temp folder was removed")?;
    log.push("cleanup: the temp folder is gone".into());
    Ok(log)
}

fn stages(base: &Path) -> Result<Vec<String>, String> {
    let io = |e: std::io::Error| e.to_string();
    let mut log = Vec::new();
    let guard = Guard::real();
    let topo = Topology::real();
    let ctl = Control::new();
    let method = |id: &str| Method::resolve(id, "").expect("built-in method");
    guard
        .check_path(base)
        .map_err(|e| format!("the temp folder itself is protected, cannot test here: {e}"))?;

    // 1. Old bytes are replaced in place: watched through a second hard link.
    let work = base.join("work");
    std::fs::create_dir_all(&work).map_err(io)?;
    let original = work.join("in-place.bin");
    let twin = base.join("twin-of-in-place.bin");
    std::fs::write(&original, secret(700_000)).map_err(io)?;
    std::fs::hard_link(&original, &twin).map_err(io)?;
    let written = overwrite_in_place(&guard, &original, &ShredOptions::new(method("dod")), &ctl)
        .map_err(|e| e.to_string())?;
    let after = std::fs::read(&twin).map_err(io)?;
    check(
        written == 2_100_000,
        "three passes were written over the file",
    )?;
    check(
        !contains(&after, SECRET),
        "the old bytes are gone from the file's clusters",
    )?;
    std::fs::remove_file(&twin).map_err(io)?;
    std::fs::remove_file(&original).map_err(io)?;
    log.push(
        "in place: 700,000 bytes overwritten 3 times; a second hard link shows no old data".into(),
    );

    // 2. Files of every awkward kind, and a folder tree with a junction.
    let plain = work.join("plain.txt");
    std::fs::write(&plain, secret(10_000)).map_err(io)?;
    let streamed = work.join("with-streams.txt");
    std::fs::write(&streamed, b"visible").map_err(io)?;
    let mut ads = long_path(&streamed).into_os_string();
    ads.push(":hidden-notes");
    std::fs::write(&ads, secret(4000)).map_err(io)?;
    check(
        list_streams(&streamed).len() == 1,
        "the alternate data stream exists",
    )?;
    let readonly = work.join("read-only.txt");
    std::fs::write(&readonly, secret(2000)).map_err(io)?;
    let mut perms = std::fs::metadata(&readonly).map_err(io)?.permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&readonly, perms).map_err(io)?;
    let mut deep = work.join("tree");
    for i in 0..10 {
        deep = deep.join(format!("level-{i:02}-with-a-long-folder-name-to-pass-260"));
    }
    std::fs::create_dir_all(long_path(&deep)).map_err(io)?;
    std::fs::write(long_path(&deep.join("deep.bin")), secret(30_000)).map_err(io)?;
    std::fs::write(work.join("tree").join("top.txt"), secret(500)).map_err(io)?;
    let outside = base.join("outside");
    std::fs::create_dir_all(&outside).map_err(io)?;
    let canary = outside.join("canary.txt");
    std::fs::write(&canary, SECRET).map_err(io)?;
    let junction = work.join("tree").join("link-to-outside");
    let has_junction = crate::sys::make_junction(&junction, &outside);

    // A dry run first: everything is listed, nothing changes.
    let mut opts = JobOptions::new(method("random"));
    opts.verify_files = true;
    opts.dry_run = true;
    let job = Job::Files(vec![work.clone()]);
    let dry = run_with(&job, &opts, &guard, &topo, &ctl, &mut |_| {});
    check(
        dry.outcome == Outcome::DryRun && dry.files == 5,
        "the dry run lists 5 files",
    )?;
    check(
        std::fs::read(&plain).map_err(io)? == secret(10_000),
        "the dry run changed nothing",
    )?;
    log.push(format!(
        "dry run: {} files, {} folders, {} link(s) would be shredded; nothing touched",
        dry.files, dry.folders, dry.links
    ));

    opts.dry_run = false;
    let report = run_with(&job, &opts, &guard, &topo, &ctl, &mut |_| {});
    check(
        report.outcome == Outcome::Completed,
        &format!("the job completed: {:?}", report.errors),
    )?;
    check(report.problems == 0, "no problems")?;
    check(
        report.files == 5 && report.streams == 1,
        "5 files and 1 alternate stream shredded",
    )?;
    check(report.verify_passed == Some(true), "verification passed")?;
    check(!work.exists(), "the folder tree is gone")?;
    check(
        std::fs::read(&canary).map_err(io)? == SECRET,
        "the junction's target outside the folder is untouched",
    )?;
    if has_junction {
        check(report.links == 1, "the junction was removed as a link")?;
        check(
            report.count(ItemStatus::LinkRemoved) == 1,
            "and reported as such",
        )?;
    }
    check(
        report.to_text().contains("ShredForge erasure report"),
        "a report was produced",
    )?;
    log.push(format!(
        "files: {} files, {} folders, {} stream, {} link shredded and verified ({} written); long paths, read-only and streams handled; link target intact",
        report.files,
        report.folders,
        report.streams,
        report.links,
        crate::util::human_size(report.bytes_written)
    ));

    // 3. A whole device, through an image file: wipe, verify, search for the old data.
    let image = base.join("test-disk.img");
    std::fs::write(&image, secret(8 * 1024 * 1024)).map_err(io)?;
    {
        let mut dev = ImageDevice::open(&image).map_err(io)?;
        check(
            device_contains(&mut dev, SECRET).map_err(io)?,
            "the image holds the old data first",
        )?;
    }
    let mut opts = JobOptions::new(method("random"));
    opts.verify_devices = Verify::Full;
    let report = run_with(
        &Job::Image {
            path: image.clone(),
        },
        &opts,
        &guard,
        &topo,
        &ctl,
        &mut |_| {},
    );
    check(
        report.outcome == Outcome::Completed,
        &format!("the image wipe completed: {:?}", report.errors),
    )?;
    check(
        report.verify_passed == Some(true),
        "the image verified in full",
    )?;
    {
        let mut dev = ImageDevice::open(&image).map_err(io)?;
        check(
            !device_contains(&mut dev, SECRET).map_err(io)?,
            "no old data anywhere on the image",
        )?;
    }
    check(
        std::fs::metadata(&image).map_err(io)?.len() == 8 * 1024 * 1024,
        "the image kept its size",
    )?;
    log.push("device (image file): 8.00 MB overwritten with random data, read back in full, old data not found".into());

    std::fs::write(&image, secret(8 * 1024 * 1024)).map_err(io)?;
    let mut opts = JobOptions::new(method("vsitr"));
    opts.verify_devices = Verify::Sample;
    let report = run_with(
        &Job::Image {
            path: image.clone(),
        },
        &opts,
        &guard,
        &topo,
        &ctl,
        &mut |_| {},
    );
    let bytes = std::fs::read(&image).map_err(io)?;
    check(
        report.outcome == Outcome::Completed && bytes.iter().all(|b| *b == 0xAA),
        "a 7-pass wipe ends with its last pattern everywhere",
    )?;
    log.push(
        "device (image file): 7-pass VSITR leaves 0xAA in every byte, samples verified".into(),
    );
    std::fs::remove_file(&image).map_err(io)?;

    // 4. Free space, capped so no real drive is filled.
    let free_dir = base.join("free-space");
    std::fs::create_dir_all(&free_dir).map_err(io)?;
    let fs_opts = FreeSpaceOptions {
        method: method("gost"),
        small_files: true,
        quota: Some(4 * 1024 * 1024),
        small_file_limit: Some(200),
        dry_run: false,
    };
    let out = wipe_free_space(&free_dir, &fs_opts, &ctl, &mut |_| {}).map_err(|e| e.to_string())?;
    check(
        out.bytes_filled == 4 * 1024 * 1024 && out.passes_done == 2,
        "filled to the cap, two passes",
    )?;
    check(out.small_files == 200, "tiny files were created")?;
    check(
        out.cleaned_up && !has_leftovers(&free_dir),
        "the temporary files were removed",
    )?;
    log.push("free space (capped at 4 MB in the temp folder): filled, rewritten, 200 tiny files, cleaned up".into());

    // 5. A pretend Recycle Bin folder.
    let bin = base.join("pretend-bin");
    std::fs::create_dir_all(&bin).map_err(io)?;
    std::fs::write(bin.join("$RSELFT1.txt"), secret(3000)).map_err(io)?;
    std::fs::write(
        bin.join("$ISELFT1.txt"),
        crate::recycle::make_info("E:\\Example\\old-letter.txt", 3000, 0),
    )
    .map_err(io)?;
    let items = crate::recycle::list_bin_dir(&bin);
    check(
        items.len() == 1 && items[0].name() == "old-letter.txt",
        "the bin record is read",
    )?;
    let paths: Vec<PathBuf> = items.iter().flat_map(|i| i.paths()).collect();
    let report = run_with(
        &Job::Files(paths),
        &JobOptions::new(method("zero")),
        &guard,
        &topo,
        &ctl,
        &mut |_| {},
    );
    check(
        report.files == 2 && crate::recycle::list_bin_dir(&bin).is_empty(),
        "the bin item and its record are shredded",
    )?;
    log.push("recycle bin (a pretend bin folder): record parsed, data and record shredded".into());

    // 6. The refusals, asked as dry runs so that nothing could happen even if one failed.
    let mut dry = JobOptions::new(method("zero"));
    dry.dry_run = true;
    let mut protected: Vec<PathBuf> = Vec::new();
    for var in ["SystemRoot", "ProgramFiles", "USERPROFILE", "SystemDrive"] {
        if let Some(v) = std::env::var_os(var) {
            let mut p = PathBuf::from(v);
            if var == "SystemDrive" {
                p = PathBuf::from(format!("{}\\", p.display()));
            }
            protected.push(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        protected.push(exe);
    }
    let count = protected.len();
    let report = run_with(
        &Job::Files(protected),
        &dry,
        &guard,
        &topo,
        &ctl,
        &mut |_| {},
    );
    check(
        report.count(ItemStatus::Refused) == count && report.files == 0 && report.folders == 0,
        "Windows, Program Files, the profile, the system drive root and the program are refused",
    )?;
    let system = topo.volumes.iter().find(|v| v.is_system);
    check(system.is_some(), "the Windows volume was identified")?;
    if let Some(v) = system {
        let r = run_with(
            &Job::Volume { letter: v.letter },
            &dry,
            &guard,
            &topo,
            &ctl,
            &mut |_| {},
        );
        check(
            r.outcome == Outcome::Refused,
            "the Windows volume cannot be wiped",
        )?;
        for d in &v.disks {
            let r = run_with(
                &Job::Disk { number: *d },
                &dry,
                &guard,
                &topo,
                &ctl,
                &mut |_| {},
            );
            check(
                r.outcome == Outcome::Refused,
                "the disk holding Windows cannot be wiped",
            )?;
        }
    }
    log.push(format!(
        "refusals: {count} protected paths, the Windows volume and its disk were all refused"
    ));
    Ok(log)
}
