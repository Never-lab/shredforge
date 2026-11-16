//! Passing paths between copies of ShredForge.
//!
//! * The **inbox**: Explorer starts one copy per selected item. The first copy
//!   opens the window; the others drop their path into the inbox folder and
//!   exit, and the window picks the paths up. So a selection of forty files
//!   gives one window with forty entries, not forty windows.
//! * The **pending list**: files that were in use can be remembered and offered
//!   again at the next sign-in (through a `RunOnce` entry), when whatever held
//!   them open is usually gone. Nothing is shredded without the usual
//!   confirmation then either.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

/// Notes older than this are from a copy that died; they are discarded.
const STALE: Duration = Duration::from_secs(120);

pub fn inbox_dir(app_dir: &Path) -> PathBuf {
    app_dir.join("inbox")
}

/// Leaves paths for the window that is already open.
pub fn send(app_dir: &Path, paths: &[PathBuf]) -> Result<(), String> {
    let dir = inbox_dir(app_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut id = [0u8; 6];
    crate::method::os_random(&mut id);
    let name: String = id.iter().map(|b| format!("{b:02x}")).collect();
    let body = paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    // Write under a temporary name first so the window never reads half a note.
    let tmp = dir.join(format!("{name}.part"));
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(format!("{name}.txt"))).map_err(|e| e.to_string())
}

/// Collects (and removes) the notes left by other copies.
pub fn drain(app_dir: &Path) -> Vec<PathBuf> {
    let dir = inbox_dir(app_dir);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut notes: Vec<(SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let modified = e.metadata().ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    notes.sort();
    let now = SystemTime::now();
    let mut out = Vec::new();
    for (modified, path) in notes {
        let age = now.duration_since(modified).unwrap_or_default();
        let is_note = path.extension().map(|x| x == "txt").unwrap_or(false);
        if is_note && age <= STALE {
            if let Ok(text) = std::fs::read_to_string(&path) {
                out.extend(
                    text.lines()
                        .filter(|l| !l.trim().is_empty())
                        .map(PathBuf::from),
                );
            }
            let _ = std::fs::remove_file(&path);
        } else if age > STALE {
            let _ = std::fs::remove_file(&path);
        }
    }
    out
}

/// The real place for the "offer again at next sign-in" entry.
pub const RUN_ONCE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce";
const RUN_ONCE_VALUE: &str = "ShredForgePending";

fn pending_file(app_dir: &Path) -> PathBuf {
    app_dir.join("pending.json")
}

/// The files waiting for the next sign-in.
pub fn pending(app_dir: &Path) -> Vec<PathBuf> {
    std::fs::read_to_string(pending_file(app_dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

/// Remembers files and asks Windows to start ShredForge once at the next
/// sign-in. `run_once` is the registry key to use (tests pass a throwaway one).
pub fn schedule(
    app_dir: &Path,
    run_once: &str,
    exe: &Path,
    paths: &[PathBuf],
) -> Result<(), String> {
    if crate::core::is_demo() {
        return Err("Demo mode: nothing is scheduled.".into());
    }
    let mut all = pending(app_dir);
    for p in paths {
        if !all.contains(p) {
            all.push(p.clone());
        }
    }
    std::fs::create_dir_all(app_dir).map_err(|e| e.to_string())?;
    let list: Vec<String> = all
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    std::fs::write(
        pending_file(app_dir),
        serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(run_once)
        .map_err(|e| format!("Could not schedule the next sign-in: {e}"))?;
    key.set_value(RUN_ONCE_VALUE, &format!("\"{}\" --pending", exe.display()))
        .map_err(|e| format!("Could not schedule the next sign-in: {e}"))
}

/// Takes the pending list (it is forgotten afterwards) and removes the
/// sign-in entry.
pub fn take_pending(app_dir: &Path, run_once: &str) -> Vec<PathBuf> {
    let list = pending(app_dir);
    if !crate::core::is_demo() {
        let _ = std::fs::remove_file(pending_file(app_dir));
        if let Ok(key) =
            RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(run_once, KEY_READ | KEY_WRITE)
        {
            let _ = key.delete_value(RUN_ONCE_VALUE);
        }
    }
    list
}

pub fn is_scheduled(run_once: &str) -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(run_once)
        .and_then(|k| k.get_value::<String, _>(RUN_ONCE_VALUE))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("shredforge-handoff-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn many_copies_end_up_in_one_list() {
        let app = temp("inbox");
        assert!(drain(&app).is_empty());
        send(&app, &[PathBuf::from("E:\\a b\\one.txt")]).unwrap();
        send(
            &app,
            &[PathBuf::from("E:\\two.txt"), PathBuf::from("E:\\Folder")],
        )
        .unwrap();
        // A half-written note and a stale one are not delivered.
        std::fs::write(inbox_dir(&app).join("x.part"), "E:\\partial").unwrap();
        let mut got = drain(&app);
        got.sort();
        assert_eq!(
            got,
            [
                PathBuf::from("E:\\Folder"),
                PathBuf::from("E:\\a b\\one.txt"),
                PathBuf::from("E:\\two.txt")
            ]
        );
        assert!(drain(&app).is_empty(), "delivered once");
        std::fs::remove_dir_all(&app).unwrap();
    }

    /// Uses a throwaway registry key, removed again at the end.
    #[test]
    fn pending_list_round_trip() {
        let app = temp("pending");
        let key = format!("Software\\ShredForgeTest-pending-{}", std::process::id());
        let exe = Path::new("C:\\Apps\\ShredForge.exe");
        assert!(!is_scheduled(&key));
        schedule(&app, &key, exe, &[PathBuf::from("E:\\busy.db")]).unwrap();
        schedule(
            &app,
            &key,
            exe,
            &[PathBuf::from("E:\\busy.db"), PathBuf::from("E:\\other.log")],
        )
        .unwrap();
        assert!(is_scheduled(&key));
        let cmd: String = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(&key)
            .unwrap()
            .get_value(RUN_ONCE_VALUE)
            .unwrap();
        assert_eq!(cmd, "\"C:\\Apps\\ShredForge.exe\" --pending");
        assert_eq!(pending(&app).len(), 2);
        assert_eq!(take_pending(&app, &key).len(), 2);
        assert!(!is_scheduled(&key));
        assert!(take_pending(&app, &key).is_empty());
        RegKey::predef(HKEY_CURRENT_USER)
            .delete_subkey_all(&key)
            .unwrap();
        std::fs::remove_dir_all(&app).unwrap();
    }
}
