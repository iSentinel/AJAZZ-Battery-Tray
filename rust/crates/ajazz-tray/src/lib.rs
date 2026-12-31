//! Display rules of the experimental tray: what text and what icon to
//! show for the current battery state, and which pop-ups to raise.
//!
//! Nothing here touches a device or a window system, so the rules are
//! tested on any computer. The Windows-only part that owns the tray icon
//! lives in the program itself (`src/shell.rs`).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod backup;
pub mod bluetooth;
pub mod chart;
pub mod closing;
pub mod dock_panel;
pub mod history;
pub mod icon;
pub mod local_api;
pub mod local_server;
pub mod names;
pub mod notice;
pub mod own_choice;
pub mod regular_app;
pub mod report_file;
pub mod request;
pub mod settings;
pub mod silence;
pub mod single;
pub mod startup;
pub mod texts;
pub mod updates;
pub mod view;
pub mod window_link;
