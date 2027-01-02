//! Windows display language (not the region/date-format preference).

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

pub fn ui_language() -> &'static str {
    // A debug build takes it from a test: the language of a first start cannot be set any
    // other way before its first card shows (`scripts/wintest/tests/found-layout-cards.ps1`).
    #[cfg(debug_assertions)]
    if let Ok(tag) = pecofence_core::brand::var("PECOFENCE_TEST_UI_LANGUAGE") {
        return pecofence_core::i18n::Language::from_locale(&tag).tag();
    }
    // SAFETY: no arguments or pointers; available on every supported Windows version.
    let id = unsafe { GetUserDefaultUILanguage() };
    if matches!(id, 0x0404 | 0x0c04 | 0x1404) {
        return "zh-TW";
    }
    match id & 0x3ff {
        0x04 => "zh-CN",
        0x11 => "ja",
        0x12 => "ko",
        0x07 => "de",
        0x0c => "fr",
        0x0a => "es",
        0x16 => "pt-BR",
        0x19 => "ru",
        0x10 => "it",
        0x1f => "tr",
        0x15 => "pl",
        _ => "en",
    }
}
