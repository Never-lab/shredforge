//! End-to-end test: files, a folder tree, a capped free-space fill and a disk
//! image, all created by the test inside the temp folder and removed again.

#[test]
fn shreds_files_folders_and_a_disk_image() {
    match shredforge::selftest::run() {
        Ok(log) => {
            for line in &log {
                println!("{line}");
            }
            assert!(log.len() >= 9, "every stage ran: {log:#?}");
        }
        Err(e) => panic!("{e}"),
    }
    let leftover = std::env::temp_dir().join(format!("shredforge-selftest-{}", std::process::id()));
    assert!(!leftover.exists(), "nothing is left behind");
}
