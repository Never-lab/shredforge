//! ShredForge: a careful secure shredder for Windows.
//!
//! The logic lives in this library so that it can be unit-tested; `main.rs`
//! only parses the command line and opens the window.
pub mod cli;
pub mod context_menu;
pub mod core;
pub mod demo;
pub mod device;
pub mod drives;
pub mod freespace;
pub mod handoff;
pub mod jobs;
pub mod method;
pub mod raw;
pub mod recycle;
pub mod report;
pub mod safety;
pub mod schedule;
pub mod selftest;
pub mod settings;
pub mod shred;
pub mod sys;
pub mod ui;
pub mod util;
