//! Plattenbau core library: all domain logic, independent of Tauri.
//!
//! See `docs/architecture.md` for the layering rules.

pub mod archive;
pub mod bluray;
pub mod disclabel;
pub mod drive_profile;
pub mod drives;
pub mod dvd;
pub mod encode;
pub mod export;
pub mod ffmpeg;
pub mod matching;
pub mod metadata;
pub mod naming;
pub mod nfo;
pub mod power;
pub mod process;
pub mod queue;
pub mod report;
pub mod rescue;
pub mod settings;
pub mod source;
pub mod tracks;
