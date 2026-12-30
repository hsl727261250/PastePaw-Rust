//! Runtime platform metadata for the Settings "About" section.
//!
//! Isolates OS-specific lookups behind a minimal seam matching `tray`, `hotkey`,
//! `paste`, and `single_instance` so `src/ui/settings/` stays free of `#[cfg(target_os)]`.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

use std::sync::OnceLock;

/// Application version from `Cargo.toml`.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// GitHub repository URL from `Cargo.toml`.
pub const REPOSITORY_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// Shortened repository URL label for display (without scheme).
pub fn repository_display_url() -> &'static str {
    REPOSITORY_URL
        .strip_prefix("https://")
        .or_else(|| REPOSITORY_URL.strip_prefix("http://"))
        .unwrap_or(REPOSITORY_URL)
}

/// Snapshot of runtime environment metadata shown in the About section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformInfo {
    /// OS name and version (e.g. `Ubuntu 26.04.1 LTS` or `Windows 11 26H2`).
    pub os: String,
    /// CPU architecture from `std::env::consts::ARCH`.
    pub arch: &'static str,
    /// Desktop environment and version on Linux (e.g. `GNOME Shell 50.1`).
    pub desktop: Option<String>,
    /// Display session type on Linux (e.g. `Wayland`, `X11`).
    pub session_type: Option<String>,
    /// `org.pastepaw.ShellHelper` protocol version on Linux.
    pub shell_helper_version: Option<u32>,
    /// Windows build number (e.g. `26200.1234`).
    pub build: Option<String>,
}

impl PlatformInfo {
    /// Two compact display lines for the Settings "平台" row.
    pub fn summary_lines(&self) -> (String, Option<String>) {
        let primary = format!("{} ({})", self.os, self.arch);
        let mut details = Vec::new();

        if let Some(desktop) = &self.desktop {
            details.push(desktop.clone());
        }
        if let Some(session) = &self.session_type {
            details.push(session.clone());
        }
        if let Some(version) = self.shell_helper_version {
            details.push(format!("ShellHelper v{version}"));
        }
        if details.is_empty()
            && let Some(build) = &self.build
        {
            details.push(crate::ui::i18n::strings().platform_build(build));
        }

        let secondary = (!details.is_empty()).then(|| details.join(" · "));
        (primary, secondary)
    }

    /// Key-value diagnostic text copied to the clipboard for issue reporting.
    pub fn diagnostics_text(&self, app_version: &str) -> String {
        let mut lines = vec![
            format!("PastePaw: v{app_version}"),
            format!("OS: {}", self.os),
        ];

        match (&self.desktop, &self.session_type) {
            (Some(desktop), Some(session)) => {
                lines.push(format!("Desktop: {desktop} ({session})"));
            }
            (Some(desktop), None) => lines.push(format!("Desktop: {desktop}")),
            (None, Some(session)) => lines.push(format!("Session: {session}")),
            (None, None) => {}
        }

        if let Some(build) = &self.build {
            lines.push(format!("Build: {build}"));
        }

        lines.push(format!("Arch: {}", self.arch));

        if let Some(version) = self.shell_helper_version {
            lines.push(format!("ShellHelper: v{version}"));
        }

        lines.join("\n")
    }
}

/// Return the cached runtime `PlatformInfo` for the current desktop session.
pub fn current() -> &'static PlatformInfo {
    static INFO: OnceLock<PlatformInfo> = OnceLock::new();
    INFO.get_or_init(|| {
        #[cfg(target_os = "linux")]
        {
            linux::collect()
        }

        #[cfg(target_os = "windows")]
        {
            windows::collect()
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
    })
}

#[cfg(any(target_os = "linux", test))]
fn unquote_os_release_value(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn parse_os_release(content: &str) -> Option<String> {
    let mut pretty_name = None;
    let mut name = None;
    let mut version_id = None;

    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = unquote_os_release_value(value);
        if value.is_empty() {
            continue;
        }
        match key.trim() {
            "PRETTY_NAME" => pretty_name = Some(value),
            "NAME" => name = Some(value),
            "VERSION_ID" => version_id = Some(value),
            _ => {}
        }
    }

    if let Some(pretty) = pretty_name {
        return Some(pretty.to_owned());
    }
    match (name, version_id) {
        (Some(name), Some(version)) => Some(format!("{name} {version}")),
        (Some(name), None) => Some(name.to_owned()),
        _ => None,
    }
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn normalize_session_type(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = match trimmed.to_ascii_lowercase().as_str() {
        "wayland" => "Wayland".to_owned(),
        "x11" => "X11".to_owned(),
        _ => trimmed.to_owned(),
    };
    Some(normalized)
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn format_windows_os(display_version: Option<&str>, current_build: Option<&str>) -> String {
    let build_number = current_build.and_then(|raw| raw.trim().parse::<u32>().ok());
    let family = match build_number {
        Some(n) if n >= 22000 => "Windows 11",
        _ => "Windows",
    };
    match display_version.map(str::trim).filter(|s| !s.is_empty()) {
        Some(version) => format!("{family} {version}"),
        None => family.to_owned(),
    }
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn format_windows_build(current_build: Option<&str>, ubr: Option<u32>) -> Option<String> {
    let build = current_build.map(str::trim).filter(|s| !s.is_empty())?;
    match ubr {
        Some(revision) => Some(format!("{build}.{revision}")),
        None => Some(build.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_os_release_prefers_pretty_name_and_falls_back() {
        let ubuntu = "NAME=\"Ubuntu\"\nVERSION_ID=\"26.04\"\nPRETTY_NAME=\"Ubuntu 26.04.1 LTS\"\n";
        assert_eq!(parse_os_release(ubuntu).as_deref(), Some("Ubuntu 26.04.1 LTS"));

        let fallback = "NAME='Ubuntu'\nVERSION_ID='26.04'\n";
        assert_eq!(parse_os_release(fallback).as_deref(), Some("Ubuntu 26.04"));
        assert_eq!(parse_os_release(""), None);
    }

    #[test]
    fn normalize_session_type_capitalizes_known_values() {
        assert_eq!(normalize_session_type("wayland").as_deref(), Some("Wayland"));
        assert_eq!(normalize_session_type("X11").as_deref(), Some("X11"));
        assert_eq!(normalize_session_type("  "), None);
    }

    #[test]
    fn linux_summary_and_diagnostics_match_expected_format() {
        let info = PlatformInfo {
            os: "Ubuntu 26.04.1 LTS".into(),
            arch: "x86_64",
            desktop: Some("GNOME Shell 50.1".into()),
            session_type: Some("Wayland".into()),
            shell_helper_version: Some(1),
            build: None,
        };
        assert_eq!(
            info.summary_lines(),
            (
                "Ubuntu 26.04.1 LTS (x86_64)".into(),
                Some("GNOME Shell 50.1 · Wayland · ShellHelper v1".into()),
            )
        );
        assert_eq!(
            info.diagnostics_text("0.1.0"),
            "PastePaw: v0.1.0\nOS: Ubuntu 26.04.1 LTS\nDesktop: GNOME Shell 50.1 (Wayland)\nArch: x86_64\nShellHelper: v1"
        );
    }

    #[test]
    fn windows_formatting_handles_display_version_and_build() {
        assert_eq!(format_windows_os(Some("26H2"), Some("26200")), "Windows 11 26H2");
        assert_eq!(format_windows_os(None, Some("26200")), "Windows 11");
        assert_eq!(format_windows_build(Some("26200"), Some(1234)).as_deref(), Some("26200.1234"));
        assert_eq!(format_windows_build(Some("26200"), None).as_deref(), Some("26200"));

        let info = PlatformInfo {
            os: "Windows 11 26H2".into(),
            arch: "x86_64",
            desktop: None,
            session_type: None,
            shell_helper_version: None,
            build: Some("26200.1234".into()),
        };
        assert_eq!(
            info.summary_lines(),
            ("Windows 11 26H2 (x86_64)".into(), Some("Build 26200.1234".into()))
        );
        assert_eq!(
            info.diagnostics_text("0.1.0"),
            "PastePaw: v0.1.0\nOS: Windows 11 26H2\nBuild: 26200.1234\nArch: x86_64"
        );
    }
}
