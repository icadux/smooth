//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod bubble;
pub mod calc;
pub mod chat;
pub mod cleanup;
pub mod codes;
pub mod config;
pub mod date;
pub mod edit;
pub mod feeds;
pub mod game;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod layouts;
pub mod looks;
pub mod profiles;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod shelf;
pub mod sound;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod toast;
pub mod translate;
pub mod tray_menu;
pub mod usage;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth Custom";
/// The program this one was made from; its settings are taken over once.
pub const ORIGIN: &str = "Smooth";
