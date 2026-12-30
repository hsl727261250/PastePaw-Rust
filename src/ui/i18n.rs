//! Application locale selection, OS detection, persistence, and preloaded `rust-i18n` tables.
//!
//! Only two locales (`zh-CN` and `en`) are supported, so both tables are eagerly resolved into
//! static [`LocalizedStrings`] instances at startup via `rust-i18n`'s generated compile-time
//! lookup. UI render paths read [`strings()`] directly (one atomic load + static reference) with
//! zero `t!()` calls, zero hash lookups, and zero per-frame string allocations for static copy.

use std::borrow::Cow;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

use gpui::SharedString;

use crate::core::AppSettings;

/// Supported UI locales.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AppLocale {
    En = 0,
    ZhCn = 1,
}

impl AppLocale {
    pub const ALL: [Self; 2] = [Self::ZhCn, Self::En];

    pub const fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::ZhCn => "中文",
            Self::En => "English",
        }
    }

    pub fn from_code(raw: &str) -> Option<Self> {
        match raw.trim() {
            "zh-CN" => Some(Self::ZhCn),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::ZhCn,
            _ => Self::En,
        }
    }
}

/// Preloaded UI strings for a single locale.
pub struct LocalizedStrings {
    // tray.*
    pub tray_history_panel: SharedString,
    pub tray_save_history: SharedString,
    pub tray_settings: SharedString,
    pub tray_quit: SharedString,

    // notice.*
    pub notice_already_running_heading: SharedString,
    notice_already_running_message_tpl: &'static str,
    pub notice_lock_failed_heading: SharedString,
    pub notice_lock_failed_message: SharedString,
    pub notice_history_load_failed_heading: SharedString,
    pub notice_history_load_failed_message: SharedString,
    pub notice_shell_helper_heading: SharedString,
    pub notice_shell_helper_message: SharedString,
    pub notice_ok: SharedString,

    // hotkey.*
    pub hotkey_restart_explorer_message: SharedString,
    pub hotkey_occupied_message: SharedString,

    // platform.*
    platform_build_tpl: &'static str,

    // settings.*
    pub settings_window_title: SharedString,
    pub settings_section_general: SharedString,
    pub settings_section_ai: SharedString,
    pub settings_section_about: SharedString,
    pub settings_theme_title: SharedString,
    pub settings_theme_description: SharedString,
    pub settings_theme_light: SharedString,
    pub settings_theme_dark: SharedString,
    pub settings_theme_system: SharedString,
    pub settings_tray_icon_title: SharedString,
    pub settings_tray_icon_description: SharedString,
    pub settings_tray_icon_light: SharedString,
    pub settings_tray_icon_dark: SharedString,
    pub settings_tray_icon_follow_theme: SharedString,
    pub settings_language_title: SharedString,
    pub settings_language_description: SharedString,
    pub settings_hotkey_title: SharedString,
    pub settings_hotkey_description: SharedString,
    pub settings_hotkey_repair_tooltip: SharedString,
    pub settings_hotkey_status_bound: SharedString,
    pub settings_hotkey_status_checking: SharedString,
    pub settings_hotkey_status_repairing: SharedString,
    pub settings_hotkey_status_occupied: SharedString,
    pub settings_hotkey_status_failed: SharedString,
    pub settings_ai_enable_title: SharedString,
    pub settings_ai_enable_description: SharedString,
    pub settings_ai_endpoint: SharedString,
    pub settings_ai_api_key: SharedString,
    pub settings_ai_model: SharedString,
    pub settings_ai_prompt: SharedString,
    pub settings_ai_prompt_placeholder: SharedString,
    pub settings_ai_modal_title: SharedString,
    settings_ai_modal_summary_tpl: &'static str,
    pub settings_ai_key_configured: SharedString,
    pub settings_ai_key_not_set: SharedString,
    pub settings_about_version_title: SharedString,
    pub settings_about_version_description: SharedString,
    pub settings_about_platform_title: SharedString,
    pub settings_about_copy: SharedString,
    pub settings_about_copied: SharedString,
    pub settings_about_feedback_title: SharedString,
    pub settings_footer_close: SharedString,
    pub settings_footer_apply: SharedString,
    pub settings_footer_applied: SharedString,

    // history.*
    pub history_default_pill: SharedString,
    pub history_search_placeholder: SharedString,
    pub history_group_new_placeholder: SharedString,
    pub history_group_rename_placeholder: SharedString,
    pub history_group_duplicate_name: SharedString,
    history_group_limit_reached_tpl: &'static str,
    pub history_empty_default_heading: SharedString,
    pub history_empty_default_subtitle: SharedString,
    pub history_empty_group_heading: SharedString,
    pub history_empty_group_subtitle: SharedString,
    pub history_empty_search_heading: SharedString,
    pub history_empty_search_subtitle: SharedString,
    pub history_empty_load_error_heading: SharedString,
    pub history_empty_load_error_subtitle: SharedString,
    pub history_card_default_source: SharedString,
    history_card_text_stats_tpl: &'static str,
    history_card_image_stats_tpl: &'static str,
    pub history_card_image_fallback: SharedString,
    pub history_menu_copy: SharedString,
    pub history_menu_pin: SharedString,
    pub history_menu_unpin: SharedString,
    pub history_menu_move_to: SharedString,
    pub history_menu_ai_analyze: SharedString,
    pub history_menu_delete: SharedString,
    pub history_menu_clear: SharedString,
    pub history_menu_rename: SharedString,
    pub history_menu_ai_explain: SharedString,
    pub history_menu_ai_translate: SharedString,
    pub history_menu_ai_more: SharedString,

    // ai.*
    pub ai_title: SharedString,
    ai_title_with_prompt_tpl: &'static str,
    pub ai_thinking: SharedString,
    pub ai_placeholder: SharedString,
}

fn load_str(locale: &str, key: &'static str) -> &'static str {
    match crate::_rust_i18n_try_translate(locale, key) {
        Some(Cow::Borrowed(text)) => text,
        Some(Cow::Owned(_)) => panic!("expected static translation for '{locale}.{key}'"),
        None => panic!("missing translation key '{locale}.{key}'"),
    }
}

fn load_shared(locale: &str, key: &'static str) -> SharedString {
    SharedString::new_static(load_str(locale, key))
}

impl LocalizedStrings {
    fn load(locale: AppLocale) -> Self {
        let code = locale.code();
        Self {
            tray_history_panel: load_shared(code, "tray.history_panel"),
            tray_save_history: load_shared(code, "tray.save_history"),
            tray_settings: load_shared(code, "tray.settings"),
            tray_quit: load_shared(code, "tray.quit"),

            notice_already_running_heading: load_shared(code, "notice.already_running_heading"),
            notice_already_running_message_tpl: load_str(code, "notice.already_running_message"),
            notice_lock_failed_heading: load_shared(code, "notice.lock_failed_heading"),
            notice_lock_failed_message: load_shared(code, "notice.lock_failed_message"),
            notice_history_load_failed_heading: load_shared(
                code,
                "notice.history_load_failed_heading",
            ),
            notice_history_load_failed_message: load_shared(
                code,
                "notice.history_load_failed_message",
            ),
            notice_shell_helper_heading: load_shared(code, "notice.shell_helper_heading"),
            notice_shell_helper_message: load_shared(code, "notice.shell_helper_message"),
            notice_ok: load_shared(code, "notice.ok"),

            hotkey_restart_explorer_message: load_shared(code, "hotkey.restart_explorer_message"),
            hotkey_occupied_message: load_shared(code, "hotkey.occupied_message"),

            platform_build_tpl: load_str(code, "platform.build"),

            settings_window_title: load_shared(code, "settings.window_title"),
            settings_section_general: load_shared(code, "settings.section.general"),
            settings_section_ai: load_shared(code, "settings.section.ai"),
            settings_section_about: load_shared(code, "settings.section.about"),
            settings_theme_title: load_shared(code, "settings.theme.title"),
            settings_theme_description: load_shared(code, "settings.theme.description"),
            settings_theme_light: load_shared(code, "settings.theme.light"),
            settings_theme_dark: load_shared(code, "settings.theme.dark"),
            settings_theme_system: load_shared(code, "settings.theme.system"),
            settings_tray_icon_title: load_shared(code, "settings.tray_icon.title"),
            settings_tray_icon_description: load_shared(code, "settings.tray_icon.description"),
            settings_tray_icon_light: load_shared(code, "settings.tray_icon.light"),
            settings_tray_icon_dark: load_shared(code, "settings.tray_icon.dark"),
            settings_tray_icon_follow_theme: load_shared(code, "settings.tray_icon.follow_theme"),
            settings_language_title: load_shared(code, "settings.language.title"),
            settings_language_description: load_shared(code, "settings.language.description"),
            settings_hotkey_title: load_shared(code, "settings.hotkey.title"),
            settings_hotkey_description: load_shared(code, "settings.hotkey.description"),
            settings_hotkey_repair_tooltip: load_shared(code, "settings.hotkey.repair_tooltip"),
            settings_hotkey_status_bound: load_shared(code, "settings.hotkey.status_bound"),
            settings_hotkey_status_checking: load_shared(code, "settings.hotkey.status_checking"),
            settings_hotkey_status_repairing: load_shared(code, "settings.hotkey.status_repairing"),
            settings_hotkey_status_occupied: load_shared(code, "settings.hotkey.status_occupied"),
            settings_hotkey_status_failed: load_shared(code, "settings.hotkey.status_failed"),
            settings_ai_enable_title: load_shared(code, "settings.ai.enable_title"),
            settings_ai_enable_description: load_shared(code, "settings.ai.enable_description"),
            settings_ai_endpoint: load_shared(code, "settings.ai.endpoint"),
            settings_ai_api_key: load_shared(code, "settings.ai.api_key"),
            settings_ai_model: load_shared(code, "settings.ai.model"),
            settings_ai_prompt: load_shared(code, "settings.ai.prompt"),
            settings_ai_prompt_placeholder: load_shared(code, "settings.ai.prompt_placeholder"),
            settings_ai_modal_title: load_shared(code, "settings.ai.modal_title"),
            settings_ai_modal_summary_tpl: load_str(code, "settings.ai.modal_summary"),
            settings_ai_key_configured: load_shared(code, "settings.ai.key_configured"),
            settings_ai_key_not_set: load_shared(code, "settings.ai.key_not_set"),
            settings_about_version_title: load_shared(code, "settings.about.version_title"),
            settings_about_version_description: load_shared(
                code,
                "settings.about.version_description",
            ),
            settings_about_platform_title: load_shared(code, "settings.about.platform_title"),
            settings_about_copy: load_shared(code, "settings.about.copy"),
            settings_about_copied: load_shared(code, "settings.about.copied"),
            settings_about_feedback_title: load_shared(code, "settings.about.feedback_title"),
            settings_footer_close: load_shared(code, "settings.footer.close"),
            settings_footer_apply: load_shared(code, "settings.footer.apply"),
            settings_footer_applied: load_shared(code, "settings.footer.applied"),

            history_default_pill: load_shared(code, "history.default_pill"),
            history_search_placeholder: load_shared(code, "history.search_placeholder"),
            history_group_new_placeholder: load_shared(code, "history.group.new_placeholder"),
            history_group_rename_placeholder: load_shared(
                code,
                "history.group.rename_placeholder",
            ),
            history_group_duplicate_name: load_shared(code, "history.group.duplicate_name"),
            history_group_limit_reached_tpl: load_str(code, "history.group.limit_reached"),
            history_empty_default_heading: load_shared(code, "history.empty.default_heading"),
            history_empty_default_subtitle: load_shared(code, "history.empty.default_subtitle"),
            history_empty_group_heading: load_shared(code, "history.empty.group_heading"),
            history_empty_group_subtitle: load_shared(code, "history.empty.group_subtitle"),
            history_empty_search_heading: load_shared(code, "history.empty.search_heading"),
            history_empty_search_subtitle: load_shared(code, "history.empty.search_subtitle"),
            history_empty_load_error_heading: load_shared(
                code,
                "history.empty.load_error_heading",
            ),
            history_empty_load_error_subtitle: load_shared(
                code,
                "history.empty.load_error_subtitle",
            ),
            history_card_default_source: load_shared(code, "history.card.default_source"),
            history_card_text_stats_tpl: load_str(code, "history.card.text_stats"),
            history_card_image_stats_tpl: load_str(code, "history.card.image_stats"),
            history_card_image_fallback: load_shared(code, "history.card.image_fallback"),
            history_menu_copy: load_shared(code, "history.menu.copy"),
            history_menu_pin: load_shared(code, "history.menu.pin"),
            history_menu_unpin: load_shared(code, "history.menu.unpin"),
            history_menu_move_to: load_shared(code, "history.menu.move_to"),
            history_menu_ai_analyze: load_shared(code, "history.menu.ai_analyze"),
            history_menu_delete: load_shared(code, "history.menu.delete"),
            history_menu_clear: load_shared(code, "history.menu.clear"),
            history_menu_rename: load_shared(code, "history.menu.rename"),
            history_menu_ai_explain: load_shared(code, "history.menu.ai_explain"),
            history_menu_ai_translate: load_shared(code, "history.menu.ai_translate"),
            history_menu_ai_more: load_shared(code, "history.menu.ai_more"),

            ai_title: load_shared(code, "ai.title"),
            ai_title_with_prompt_tpl: load_str(code, "ai.title_with_prompt"),
            ai_thinking: load_shared(code, "ai.thinking"),
            ai_placeholder: load_shared(code, "ai.placeholder"),
        }
    }

    pub fn notice_already_running_message(&self, hotkey: &str) -> String {
        self.notice_already_running_message_tpl
            .replace("%{hotkey}", hotkey)
    }

    pub fn platform_build(&self, build: &str) -> String {
        self.platform_build_tpl.replace("%{build}", build)
    }

    pub fn settings_ai_modal_summary(
        &self,
        base_url: &str,
        model: &str,
        key_status: &str,
    ) -> String {
        rust_i18n::replace_patterns(
            self.settings_ai_modal_summary_tpl,
            &["base_url", "model", "key_status"],
            &[base_url.to_owned(), model.to_owned(), key_status.to_owned()],
        )
    }

    pub fn history_group_limit_reached(&self, max: usize) -> String {
        self.history_group_limit_reached_tpl
            .replace("%{max}", &max.to_string())
    }

    pub fn history_card_text_stats(&self, count: usize) -> String {
        self.history_card_text_stats_tpl
            .replace("%{count}", &count.to_string())
    }

    pub fn history_card_image_stats(&self, kb: u64) -> String {
        self.history_card_image_stats_tpl
            .replace("%{kb}", &kb.to_string())
    }

    pub fn ai_title_with_prompt(&self, prompt: &str) -> String {
        self.ai_title_with_prompt_tpl.replace("%{prompt}", prompt)
    }
}

static EN_STRINGS: LazyLock<LocalizedStrings> = LazyLock::new(|| LocalizedStrings::load(AppLocale::En));
static ZH_CN_STRINGS: LazyLock<LocalizedStrings> =
    LazyLock::new(|| LocalizedStrings::load(AppLocale::ZhCn));
static ACTIVE_LOCALE: AtomicU8 = AtomicU8::new(AppLocale::En as u8);

/// Map a POSIX or BCP-47 locale tag (e.g. `zh_CN.UTF-8`, `zh-Hans`, `en-US`) to a supported locale.
pub fn locale_from_tag(raw: &str) -> AppLocale {
    let normalized = raw.trim().to_ascii_lowercase().replace('_', "-");
    let primary_and_region = normalized
        .split(['.', '@'])
        .next()
        .unwrap_or_default();
    if primary_and_region == "zh" || primary_and_region.starts_with("zh-") {
        AppLocale::ZhCn
    } else {
        AppLocale::En
    }
}

fn detect_system_locale() -> AppLocale {
    #[cfg(target_os = "linux")]
    {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(value) = std::env::var(var)
                && !value.trim().is_empty()
            {
                return locale_from_tag(&value);
            }
        }
        AppLocale::En
    }

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;

        const LOCALE_NAME_MAX_LENGTH: usize = 85;
        let mut buf = [0u16; LOCALE_NAME_MAX_LENGTH];
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            let tag = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
            return locale_from_tag(&tag);
        }
        AppLocale::En
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

fn resolve_startup_locale(saved_language: Option<&str>, system_locale: AppLocale) -> AppLocale {
    match saved_language {
        Some(raw) => match AppLocale::from_code(raw) {
            Some(locale) => locale,
            None => {
                tracing::warn!(
                    language = raw,
                    fallback = system_locale.code(),
                    "unrecognized saved language; falling back to system locale"
                );
                system_locale
            }
        },
        None => system_locale,
    }
}

/// Eagerly preload both language tables into memory and select the initial active locale.
pub fn init() -> AppLocale {
    let _ = (&*EN_STRINGS, &*ZH_CN_STRINGS);
    let settings = AppSettings::load_default();
    let system_locale = detect_system_locale();
    let locale = resolve_startup_locale(settings.language.as_deref(), system_locale);
    ACTIVE_LOCALE.store(locale as u8, Ordering::Release);
    rust_i18n::set_locale(locale.code());
    tracing::info!(
        locale = locale.code(),
        saved = ?settings.language,
        system = system_locale.code(),
        "initialized preloaded locales"
    );
    locale
}

/// Return the currently active locale.
pub fn current() -> AppLocale {
    AppLocale::from_u8(ACTIVE_LOCALE.load(Ordering::Acquire))
}

/// Return the preloaded string table for `locale`.
pub fn strings_for(locale: AppLocale) -> &'static LocalizedStrings {
    match locale {
        AppLocale::En => &EN_STRINGS,
        AppLocale::ZhCn => &ZH_CN_STRINGS,
    }
}

/// Return the preloaded string table for the active locale.
pub fn strings() -> &'static LocalizedStrings {
    strings_for(current())
}

/// Apply `locale` immediately in memory and persist it to `~/.pastepaw-rust/settings.json`.
/// Persistence failures are logged without blocking the in-memory switch.
pub fn apply(locale: AppLocale) {
    ACTIVE_LOCALE.store(locale as u8, Ordering::Release);
    rust_i18n::set_locale(locale.code());
    if let Err(err) = AppSettings::update_default(|settings| {
        settings.language = Some(locale.code().to_owned());
    }) {
        tracing::error!(
            locale = locale.code(),
            error = %err,
            "failed to persist language setting"
        );
    }
    tracing::info!(locale = locale.code(), "active locale updated");
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    fn extract_placeholders(value: &str) -> BTreeSet<String> {
        let mut placeholders = BTreeSet::new();
        let mut rest = value;
        while let Some(start) = rest.find("%{") {
            let after_open = &rest[start + 2..];
            if let Some(end) = after_open.find('}') {
                placeholders.insert(after_open[..end].to_owned());
                rest = &after_open[end + 1..];
            } else {
                break;
            }
        }
        placeholders
    }

    fn parse_locale_yaml_entries(content: &str) -> BTreeMap<String, BTreeSet<String>> {
        let mut entries = BTreeMap::new();
        let mut stack: Vec<(usize, String)> = Vec::new();

        for (idx, raw_line) in content.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed_start = raw_line.trim_start_matches(' ');
            if trimmed_start.is_empty() || trimmed_start.starts_with('#') {
                continue;
            }
            let indent = raw_line.len() - trimmed_start.len();
            assert_eq!(indent % 2, 0, "line {line_no}: expected 2-space indentation");

            let (key, raw_value) = trimmed_start
                .split_once(':')
                .unwrap_or_else(|| panic!("line {line_no}: missing ':' separator"));
            let key = key.trim();
            let value = raw_value.trim();

            while stack.last().is_some_and(|(level, _)| *level >= indent) {
                stack.pop();
            }

            if value.is_empty() {
                stack.push((indent, key.to_owned()));
                continue;
            }

            if stack.is_empty() && key == "_version" {
                continue;
            }

            let mut full_key_parts: Vec<&str> = stack.iter().map(|(_, part)| part.as_str()).collect();
            full_key_parts.push(key);
            let full_key = full_key_parts.join(".");

            let unquoted = value
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(value);
            assert!(!unquoted.is_empty(), "key '{full_key}' must not be empty");
            let prev = entries.insert(full_key.clone(), extract_placeholders(unquoted));
            assert!(prev.is_none(), "duplicate locale key '{full_key}'");
        }

        entries
    }

    #[test]
    fn locale_tag_mapping_handles_chinese_and_other_tags() {
        assert_eq!(locale_from_tag("zh"), AppLocale::ZhCn);
        assert_eq!(locale_from_tag("zh_CN.UTF-8"), AppLocale::ZhCn);
        assert_eq!(locale_from_tag("zh-Hans-CN"), AppLocale::ZhCn);
        assert_eq!(locale_from_tag("zh_TW@euro"), AppLocale::ZhCn);
        assert_eq!(locale_from_tag("en_US.UTF-8"), AppLocale::En);
        assert_eq!(locale_from_tag("C"), AppLocale::En);
        assert_eq!(locale_from_tag(""), AppLocale::En);
    }

    #[test]
    fn resolve_startup_locale_prefers_valid_saved_value() {
        assert_eq!(resolve_startup_locale(Some("zh-CN"), AppLocale::En), AppLocale::ZhCn);
        assert_eq!(resolve_startup_locale(Some("en"), AppLocale::ZhCn), AppLocale::En);
        assert_eq!(resolve_startup_locale(Some("fr-FR"), AppLocale::ZhCn), AppLocale::ZhCn);
        assert_eq!(resolve_startup_locale(None, AppLocale::En), AppLocale::En);
    }

    #[test]
    fn preloaded_tables_resolve_every_field_for_both_locales() {
        let en = strings_for(AppLocale::En);
        let zh = strings_for(AppLocale::ZhCn);
        assert_eq!(en.settings_footer_applied.as_ref(), "Applied");
        assert_eq!(zh.settings_footer_applied.as_ref(), "已应用");
        assert_eq!(
            en.settings_ai_modal_summary("https://example.com", "gpt-4o", "Configured"),
            "Base URL: https://example.com  |  Model: gpt-4o  |  API Key: Configured"
        );
        assert_eq!(
            zh.settings_ai_modal_summary("https://example.com", "gpt-4o", "已配置"),
            "端点：https://example.com  |  模型：gpt-4o  |  API Key：已配置"
        );
    }

    #[test]
    fn zh_cn_and_en_locale_files_have_identical_keys_and_placeholders() {
        let mut available = rust_i18n::available_locales!();
        available.sort();
        assert_eq!(available, vec!["en", "zh-CN"]);

        let zh = parse_locale_yaml_entries(include_str!(
            "../../dependencies/locales/zh-CN.yml"
        ));
        let en = parse_locale_yaml_entries(include_str!(
            "../../dependencies/locales/en.yml"
        ));

        let zh_keys: BTreeSet<&str> = zh.keys().map(String::as_str).collect();
        let en_keys: BTreeSet<&str> = en.keys().map(String::as_str).collect();
        let missing_in_en: Vec<&str> = zh_keys.difference(&en_keys).copied().collect();
        let missing_in_zh: Vec<&str> = en_keys.difference(&zh_keys).copied().collect();
        assert!(
            missing_in_en.is_empty() && missing_in_zh.is_empty(),
            "locale key mismatch: missing_in_en={missing_in_en:?}, missing_in_zh={missing_in_zh:?}"
        );

        for (key, zh_vars) in &zh {
            let en_vars = &en[key];
            assert_eq!(
                zh_vars, en_vars,
                "placeholder mismatch for key '{key}': zh-CN={zh_vars:?}, en={en_vars:?}"
            );
        }
    }
}
