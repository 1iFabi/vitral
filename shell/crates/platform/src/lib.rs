//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod agents;
pub mod apps;
mod arke;
pub mod audio;
pub mod clipboard;
mod curtain;
pub mod chord;
pub mod desktop;
pub mod discord;
pub mod files;
pub mod image;
pub mod keys;
pub mod lock;
pub mod media;
pub mod net;
pub mod notify;
pub mod peek;
pub mod power;
pub mod privacy;
pub mod scene;
pub mod spotify;
pub mod sqlite;
pub mod stats;
pub mod taskbar;
pub mod tray;
pub mod util;
pub mod viewer;
pub mod wallpaper;
pub mod web;
pub mod wins;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};
