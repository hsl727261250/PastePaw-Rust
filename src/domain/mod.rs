//! Pure domain model, business rules, and seam traits (ports) for Phase 1.
//!
//! This module MUST stay free of GPUI, SQL, HTTP, and OS-specific dependencies.

pub mod ai;
pub mod clip;
pub mod error;
pub mod ingestion;
pub mod ports;
pub mod settings;
