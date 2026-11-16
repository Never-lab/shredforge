//! The Explorer right-click entry "Shred with ShredForge".
//!
//! Registered per user under `HKCU\Software\Classes`, so no administrator
//! rights are needed and other accounts are not affected. The entry only ever
//! starts ShredForge with the clicked path; ShredForge then shows what would
//! be destroyed and waits for confirmation.
//!
//! On Windows 11 classic entries like this one appear under "Show more
//! options" (or directly with Shift + right-click).

use std::path::Path;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

/// The real location. Tests pass a throwaway key instead.
pub const CLASSES: &str = "Software\\Classes";
pub const VERB: &str = "ShredForge";
pub const LABEL: &str = "Shred with ShredForge";
const BIN_CLSID: &str = "CLSID\\{645FF040-5081-101B-9F08-00AA002F954E}";

/// `(class, label, arguments)`
fn entries() -> [(&'static str, &'static str, &'static str); 4] {
    [
        ("*", LABEL, "--menu \"%1\""),
        ("Directory", LABEL, "--menu \"%1\""),
        ("Drive", "Wipe with ShredForge…", "--menu \"%1\""),
        (BIN_CLSID, "Shred contents with ShredForge", "--recycle-bin"),
    ]
}

/// The command line Explorer runs for one entry.
pub fn command_line(exe: &Path, arguments: &str) -> String {
    format!("\"{}\" {arguments}", exe.display())
}

/// Adds (or refreshes) the entries for files, folders, drives and the Recycle Bin.
pub fn register(classes: &str, exe: &Path) -> Result<(), String> {
    if crate::core::is_demo() {
        return Err("Demo mode: the Explorer menu is not changed.".into());
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for (class, label, arguments) in entries() {
        let path = format!("{classes}\\{class}\\shell\\{VERB}");
        let (key, _) = hkcu
            .create_subkey(&path)
            .map_err(|e| format!("Could not write the Explorer menu entry: {e}"))?;
        let set = |name: &str, value: &str| {
            key.set_value(name, &value.to_string())
                .map_err(|e| format!("Could not write the Explorer menu entry: {e}"))
        };
        set("", label)?;
        set("Icon", &format!("\"{}\",0", exe.display()))?;
        if class != BIN_CLSID {
            // Start one copy per selected item without the 15-item limit; the
            // copies hand their paths to the first window.
            set("MultiSelectModel", "Player")?;
        }
        let (cmd, _) = hkcu
            .create_subkey(format!("{path}\\command"))
            .map_err(|e| format!("Could not write the Explorer menu entry: {e}"))?;
        cmd.set_value("", &command_line(exe, arguments))
            .map_err(|e| format!("Could not write the Explorer menu entry: {e}"))?;
    }
    Ok(())
}

fn is_empty_key(hkcu: &RegKey, path: &str) -> bool {
    hkcu.open_subkey_with_flags(path, KEY_READ)
        .map(|k| k.enum_keys().next().is_none() && k.enum_values().next().is_none())
        .unwrap_or(false)
}

/// Removes the entries, and the keys that were only created to hold them.
pub fn unregister(classes: &str) -> Result<(), String> {
    if crate::core::is_demo() {
        return Err("Demo mode: the Explorer menu is not changed.".into());
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for (class, _, _) in entries() {
        let shell = format!("{classes}\\{class}\\shell");
        if let Ok(key) = hkcu.open_subkey_with_flags(&shell, KEY_READ | KEY_WRITE) {
            match key.delete_subkey_all(VERB) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Could not remove the Explorer menu entry: {e}")),
            }
        }
        // Tidy up empty parents, never anything that holds other data.
        for parent in [shell, format!("{classes}\\{class}")] {
            if is_empty_key(&hkcu, &parent) {
                let _ = hkcu.delete_subkey(&parent);
            } else {
                break;
            }
        }
    }
    Ok(())
}

/// Is the entry present, and does it point at this program?
pub fn status(classes: &str, exe: &Path) -> MenuStatus {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(cmd) = hkcu.open_subkey(format!("{classes}\\*\\shell\\{VERB}\\command")) else {
        return MenuStatus::Off;
    };
    let line: String = cmd.get_value("").unwrap_or_default();
    if line.to_lowercase() == command_line(exe, "--menu \"%1\"").to_lowercase() {
        MenuStatus::On
    } else {
        MenuStatus::OtherCopy
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuStatus {
    Off,
    On,
    /// Registered, but for a ShredForge.exe somewhere else (a moved portable copy).
    OtherCopy,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs against a throwaway key, which is removed again at the end.
    #[test]
    fn register_and_unregister_leave_nothing_behind() {
        let base = format!("Software\\ShredForgeTest-{}", std::process::id());
        let classes = format!("{base}\\Classes");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let exe = Path::new("C:\\Apps\\Shred Forge\\ShredForge.exe");
        assert_eq!(status(&classes, exe), MenuStatus::Off);

        // Something that is not ours lives next to the entry and must survive.
        let (other, _) = hkcu
            .create_subkey(format!("{classes}\\Directory\\shell\\OtherTool"))
            .unwrap();
        other.set_value("", &"Other tool").unwrap();

        register(&classes, exe).unwrap();
        register(&classes, exe).unwrap();
        assert_eq!(status(&classes, exe), MenuStatus::On);
        assert_eq!(
            status(&classes, Path::new("D:\\Elsewhere\\ShredForge.exe")),
            MenuStatus::OtherCopy
        );
        for class in ["*", "Directory", "Drive"] {
            let key = hkcu
                .open_subkey(format!("{classes}\\{class}\\shell\\{VERB}"))
                .unwrap();
            let icon: String = key.get_value("Icon").unwrap();
            assert_eq!(icon, "\"C:\\Apps\\Shred Forge\\ShredForge.exe\",0");
            let multi: String = key.get_value("MultiSelectModel").unwrap();
            assert_eq!(multi, "Player");
            let cmd: String = key.open_subkey("command").unwrap().get_value("").unwrap();
            assert_eq!(
                cmd,
                "\"C:\\Apps\\Shred Forge\\ShredForge.exe\" --menu \"%1\""
            );
        }
        let label: String = hkcu
            .open_subkey(format!("{classes}\\*\\shell\\{VERB}"))
            .unwrap()
            .get_value("")
            .unwrap();
        assert_eq!(label, "Shred with ShredForge");
        let bin: String = hkcu
            .open_subkey(format!("{classes}\\{BIN_CLSID}\\shell\\{VERB}\\command"))
            .unwrap()
            .get_value("")
            .unwrap();
        assert!(bin.ends_with("--recycle-bin"));

        unregister(&classes).unwrap();
        unregister(&classes).unwrap();
        assert_eq!(status(&classes, exe), MenuStatus::Off);
        assert!(
            hkcu.open_subkey(format!("{classes}\\*")).is_err(),
            "empty parents are tidied"
        );
        assert!(hkcu.open_subkey(format!("{classes}\\{BIN_CLSID}")).is_err());
        assert!(
            hkcu.open_subkey(format!("{classes}\\Directory\\shell\\OtherTool"))
                .is_ok(),
            "other tools' entries are untouched"
        );

        hkcu.delete_subkey_all(&base).unwrap();
        assert!(hkcu.open_subkey(&base).is_err());
    }
}
