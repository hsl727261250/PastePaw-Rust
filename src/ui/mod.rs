//! GPUI presentation layer for Phase 1.
//!
//! Views talk to `app` services and hold only ephemeral UI state
//! (selected clip, search text, active AI panel / AI settings overlay).

pub mod actions;
pub mod components;
pub mod demo;
pub mod icons;
pub mod layout;
pub mod shell;
pub mod theme;
pub mod window_shell;
