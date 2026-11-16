//! Types shared by every engine: cancellation, progress and failures.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static DEMO: AtomicBool = AtomicBool::new(false);

/// Demo mode shows invented drives and files; while it is on, every function
/// that could destroy or change anything refuses to run.
pub fn set_demo(on: bool) {
    DEMO.store(on, Ordering::SeqCst);
}

pub fn is_demo() -> bool {
    DEMO.load(Ordering::SeqCst)
}

/// Call at the top of every function that changes the system.
pub fn guard_write() -> Result<(), Fail> {
    if is_demo() {
        Err(Fail::Refused(
            "Demo mode: nothing is changed on this PC.".into(),
        ))
    } else {
        Ok(())
    }
}

/// Why an operation stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fail {
    /// The user cancelled.
    Cancelled,
    /// A safety rule forbids it. Never retried, never overridden.
    Refused(String),
    /// Something went wrong.
    Error(String),
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fail::Cancelled => write!(f, "Cancelled."),
            Fail::Refused(s) | Fail::Error(s) => write!(f, "{s}"),
        }
    }
}

impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Self {
        Fail::Error(io_message(&e))
    }
}

/// A Windows error in plain words where the cause is a common one.
pub fn io_message(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(5) => {
            "Access denied. The item may need administrator rights or belong to another user."
                .into()
        }
        Some(32) | Some(33) => "The file is in use by another program.".into(),
        Some(2) | Some(3) => "The item no longer exists.".into(),
        Some(19) => "The drive is write-protected.".into(),
        Some(21) => "The drive is not ready.".into(),
        Some(112) | Some(39) => "The drive is full.".into(),
        Some(1117) => "The drive reported a read or write error.".into(),
        Some(code) => {
            let text = e.to_string();
            let text = text.split(" (os error").next().unwrap_or(&text).to_string();
            format!("{text} (Windows error {code})")
        }
        None => e.to_string(),
    }
}

/// Is this "in use by another program"?
pub fn is_sharing_violation(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(32) | Some(33))
}

pub fn is_access_denied(e: &std::io::Error) -> bool {
    e.raw_os_error() == Some(5)
}

/// Shared between the window and a running job: pause and cancel.
#[derive(Default)]
pub struct Control {
    cancel: AtomicBool,
    pause: AtomicBool,
}

impl Control {
    pub fn new() -> Control {
        Control::default()
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
    pub fn set_paused(&self, paused: bool) {
        self.pause.store(paused, Ordering::SeqCst);
    }
    pub fn is_paused(&self) -> bool {
        self.pause.load(Ordering::SeqCst)
    }
    /// Called between chunks of work: waits while paused, fails once cancelled.
    pub fn checkpoint(&self) -> Result<(), Fail> {
        loop {
            if self.is_cancelled() {
                return Err(Fail::Cancelled);
            }
            if !self.is_paused() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    }
}

/// What a job is doing right now.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// `Overwriting`, `Verifying`, `Filling free space`, …
    pub phase: String,
    /// The file or device being worked on.
    pub item: String,
    /// 1-based pass number and the number of passes (0 when not applicable).
    pub pass: u32,
    pub passes: u32,
    /// What this pass writes (`random`, `zeros`, …).
    pub pass_label: String,
    /// Bytes done and expected over the whole job.
    pub done: u64,
    pub total: u64,
    pub items_done: u64,
    pub items_total: u64,
}

/// How thoroughly the last pass is read back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Verify {
    #[default]
    None,
    /// Read back samples spread over the whole device.
    Sample,
    /// Read back every byte.
    Full,
}

impl Verify {
    pub fn label(self) -> &'static str {
        match self {
            Verify::None => "Not verified",
            Verify::Sample => "Samples read back",
            Verify::Full => "Everything read back",
        }
    }
}
