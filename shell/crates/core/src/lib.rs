//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod calc;
pub mod codes;
pub mod config;
pub mod date;
pub mod discord;
pub mod edit;
pub mod fan;
pub mod feeds;
pub mod groups;
pub mod heard;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod lyrics;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod spotify;
pub mod stained;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod tiling;
pub mod toast;
pub mod tray_menu;
pub mod usage;
pub mod walls;
pub mod wheel;
pub mod widgets;

pub use vitral_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Vitral Shell";
