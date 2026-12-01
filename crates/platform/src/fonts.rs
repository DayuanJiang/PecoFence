//! Font availability. Windows 11 ships Segoe UI Variable and Segoe Fluent Icons; Windows 10
//! has Segoe UI and Segoe MDL2 Assets instead. Each face is resolved once per process.

use std::sync::OnceLock;

use crate::bindings::*;
use crate::wide::{from_wide, to_wide};
use windows_core::{PCWSTR, PWSTR};

/// True when GDI resolves `face` to a font of that exact family name (the font mapper
/// silently substitutes another family when the requested one is not installed).
pub fn font_installed(face: &str) -> bool {
    resolved_face(face).is_some_and(|actual| actual.eq_ignore_ascii_case(face))
}

/// Whether a font family is installed under the name `face`, in any language: GDI reports
/// Microsoft YaHei as 微软雅黑 on a Chinese system. A name no font has gets the same
/// substitute as a made-up one.
pub fn font_family_exists(face: &str) -> bool {
    match resolved_face(face) {
        Some(actual) => {
            actual.eq_ignore_ascii_case(face)
                || resolved_face("PecoFence Missing Font").is_some_and(|other| other != actual)
        }
        None => false,
    }
}

/// The font families a user can pick for the fence text (字体, feedback #208), sorted, by the
/// names GDI shows (微软雅黑 on a Chinese system), read once. Only outline fonts DirectWrite can
/// draw; no vertical (`@`) variants and no symbol fonts.
pub fn families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let names = tidy_families(enum_families());
        tracing::info!(count = names.len(), "font families listed");
        names
    })
}

/// NEWTEXTMETRICW up to `ntmFlags` (TEXTMETRICW: 11 LONGs, 4 WCHARs, 5 BYTEs).
#[repr(C)]
struct NewTextMetric {
    _longs: [i32; 11],
    _chars: [u16; 4],
    _bytes: [u8; 5],
    ntm_flags: u32,
}

/// Every family GDI lists for any character set, as it lists them.
fn enum_families() -> Vec<String> {
    windows_core::link!("gdi32.dll" "system" fn EnumFontFamiliesExW(hdc: HDC, font: *const LOGFONTW, proc: Option<unsafe extern "system" fn(*const LOGFONTW, *const NewTextMetric, u32, LPARAM) -> i32>, lparam: LPARAM, flags: u32) -> i32);
    const RASTER_FONTTYPE: u32 = 1;
    const DEVICE_FONTTYPE: u32 = 2;
    const TRUETYPE_FONTTYPE: u32 = 4;
    const NTM_PS_OPENTYPE: u32 = 0x0002_0000;
    const NTM_TT_OPENTYPE: u32 = 0x0004_0000;
    const SYMBOL_CHARSET: u8 = 2;
    unsafe extern "system" fn found(
        font: *const LOGFONTW,
        metric: *const NewTextMetric,
        kind: u32,
        list: LPARAM,
    ) -> i32 {
        // A raster or device font comes with a TEXTMETRICW only, which ends before
        // `ntmFlags`; DirectWrite draws neither, so they are passed over unread.
        if kind & (RASTER_FONTTYPE | DEVICE_FONTTYPE) != 0 {
            return 1;
        }
        // SAFETY: GDI hands an ENUMLOGFONTEXW (it starts with the LOGFONTW) and, for the
        // outline fonts left, a NEWTEXTMETRICEXW (it starts with the NEWTEXTMETRICW); `list` is
        // the Vec `enum_families` passed.
        let (font, flags, list) = unsafe {
            (
                &*font,
                (*metric).ntm_flags,
                &mut *(list.0 as *mut Vec<String>),
            )
        };
        let outline =
            kind & TRUETYPE_FONTTYPE != 0 || flags & (NTM_PS_OPENTYPE | NTM_TT_OPENTYPE) != 0;
        if outline && font.lfCharSet != SYMBOL_CHARSET {
            let len = font.lfFaceName.iter().position(|&c| c == 0).unwrap_or(32);
            list.push(from_wide(&font.lfFaceName[..len]));
        }
        1
    }
    let mut list: Vec<String> = Vec::new();
    let query = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET as u8,
        ..Default::default()
    };
    // SAFETY: the DC lives for the call; the callback writes only into `list`, which outlives it.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.0.is_null() {
            return list;
        }
        EnumFontFamiliesExW(
            dc,
            &query,
            Some(found),
            LPARAM(&mut list as *mut Vec<String> as isize),
            0,
        );
        let _ = DeleteDC(dc);
    }
    list
}

/// GDI's family list made pickable: each name once, without `@` variants, without a weight or
/// width GDI lists as a family of its own beside its family ("Segoe UI Semibold" beside
/// "Segoe UI"), which DirectWrite knows only as a weight of that family, and without a name GDI
/// cut at 31 characters ("Bahnschrift SemiBold SemiConden"), which no font has.
fn tidy_families(listed: Vec<String>) -> Vec<String> {
    const STYLES: &str = "thin hairline extralight ultralight light semilight demilight book \
        regular medium semibold demibold bold extrabold ultrabold black heavy extrablack \
        ultrablack condensed semicondensed narrow extended semiexpanded expanded italic oblique \
        sb sl lt md bd xb";
    let mut names: Vec<String> = Vec::new();
    for name in listed {
        let name = name.trim().to_string();
        if name.is_empty() || name.starts_with('@') || name.encode_utf16().count() >= 31 {
            continue;
        }
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let style_of = |name: &str| {
        lower.iter().any(|base| {
            name.len() > base.len()
                && name.starts_with(base.as_str())
                && name[base.len()..].starts_with(' ')
                && name[base.len()..]
                    .split_whitespace()
                    .all(|word| STYLES.split_whitespace().any(|style| style == word))
        })
    };
    let mut kept: Vec<String> = names
        .into_iter()
        .zip(&lower)
        .filter(|(_, low)| !style_of(low))
        .map(|(name, _)| name)
        .collect();
    kept.sort_by_key(|n| n.to_lowercase());
    kept
}

/// The family GDI picks for a font named `face`.
fn resolved_face(face: &str) -> Option<String> {
    with_font(face, |dc| {
        let mut buf = [0u16; 64];
        // SAFETY: `buf` holds the 64 characters its length says.
        let len = unsafe { GetTextFaceW(dc, buf.len() as i32, Some(PWSTR(buf.as_mut_ptr()))) };
        (len > 0).then(|| {
            let actual = from_wide(&buf[..(len as usize).min(buf.len())]);
            actual.trim_end_matches('\0').to_string()
        })
    })
}

/// Runs `read` with a memory DC that has the font GDI picks for `face` selected.
fn with_font<R>(face: &str, read: impl FnOnce(HDC) -> Option<R>) -> Option<R> {
    let wide = to_wide(face);
    // SAFETY: every GDI object created here is released before returning.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.0.is_null() {
            return None;
        }
        let font = CreateFontW(
            -12,
            0,
            0,
            0,
            FW_NORMAL,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            PCWSTR(wide.as_ptr()),
        );
        let mut result = None;
        if !font.0.is_null() {
            let old = SelectObject(dc, HGDIOBJ(font.0));
            result = read(dc);
            SelectObject(dc, old);
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
        let _ = DeleteDC(dc);
        result
    }
}

fn pick(
    cell: &'static OnceLock<&'static str>,
    preferred: &'static str,
    fallback: &'static str,
) -> &'static str {
    cell.get_or_init(|| {
        if font_installed(preferred) {
            preferred
        } else {
            tracing::info!(preferred, fallback, "font not installed; using fallback");
            fallback
        }
    })
}

/// Body text: Segoe UI Variable Text, or Segoe UI on Windows 10.
pub fn text_face() -> &'static str {
    static FACE: OnceLock<&'static str> = OnceLock::new();
    pick(&FACE, "Segoe UI Variable Text", "Segoe UI")
}

/// Captions and labels: Segoe UI Variable Small, or Segoe UI on Windows 10.
pub fn small_face() -> &'static str {
    static FACE: OnceLock<&'static str> = OnceLock::new();
    pick(&FACE, "Segoe UI Variable Small", "Segoe UI")
}

/// Headings: Segoe UI Variable Display, or Segoe UI on Windows 10.
pub fn display_face() -> &'static str {
    static FACE: OnceLock<&'static str> = OnceLock::new();
    pick(&FACE, "Segoe UI Variable Display", "Segoe UI")
}

/// Han text drawn with GDI (the Peek search list) as the fence titles draw it with DirectWrite:
/// the face `pecofence_core::i18n::han_for` gives the UI language (GDI's own fallback on an
/// English Windows drew 下载 in Japanese or Traditional forms). Segoe UI when it is missing.
pub fn han_text_face() -> &'static str {
    static FACE: OnceLock<&'static str> = OnceLock::new();
    let (_, preferred) = pecofence_core::i18n::han_for(crate::locale::ui_language());
    pick(&FACE, preferred, text_face())
}

/// The face of PecoFence's own menus (`menu_w11`) while PecoFence speaks Chinese, Japanese or
/// Korean: the Han face, since on an English Windows the fallback of Windows' menu font draws 下载
/// in Japanese or Traditional forms. None in every other language: the menus are in Windows' own
/// menu font, as Windows' menus and PecoFence's up to 0.5.1 are.
pub fn han_menu_face() -> Option<&'static str> {
    use pecofence_core::i18n::Language;
    matches!(
        pecofence_core::i18n::language(),
        Language::SimplifiedChinese
            | Language::TraditionalChinese
            | Language::Japanese
            | Language::Korean
    )
    .then(han_text_face)
}

/// Glyph font: Segoe Fluent Icons, or Segoe MDL2 Assets on Windows 10. The two fonts share
/// their code points for everything this app draws except `Hide` (see `fluent_icons`).
pub fn icon_face() -> &'static str {
    static FACE: OnceLock<&'static str> = OnceLock::new();
    pick(&FACE, "Segoe Fluent Icons", "Segoe MDL2 Assets")
}

/// True when the glyph font is Segoe Fluent Icons rather than the MDL2 fallback.
pub fn fluent_icons() -> bool {
    icon_face() == "Segoe Fluent Icons"
}

/// Whether the glyph font has `glyph`. Segoe MDL2 Assets grew with the Windows 10 releases:
/// the one of version 1809 (font version 1.68) lacks code points the later ones have, and a
/// glyph a font lacks is drawn as an empty box. True when GDI cannot tell.
pub fn icon_font_has(glyph: char) -> bool {
    face_has(icon_face(), glyph).unwrap_or(true)
}

/// Whether Segoe Fluent Icons or Segoe MDL2 Assets, as far as they are installed, has `glyph`:
/// what a page that names both as its icon font draws as the icon. `None` when GDI cannot
/// tell for one of them, or neither is installed.
pub fn icon_fonts_have(glyph: char) -> Option<bool> {
    let mut asked = false;
    for face in ["Segoe Fluent Icons", "Segoe MDL2 Assets"] {
        if font_installed(face) {
            if face_has(face, glyph)? {
                return Some(true);
            }
            asked = true;
        }
    }
    asked.then_some(false)
}

/// Whether the font GDI picks for `face` has `glyph`. `None` when GDI cannot tell.
fn face_has(face: &str, glyph: char) -> Option<bool> {
    windows_core::link!("gdi32.dll" "system" fn GetGlyphIndicesW(hdc: HDC, text: PCWSTR, count: i32, indices: *mut u16, flags: u32) -> u32);
    /// The index of a character the font lacks is 0xFFFF.
    const GGI_MARK_NONEXISTING_GLYPHS: u32 = 1;
    let mut buf = [0u16; 2];
    let text = glyph.encode_utf16(&mut buf);
    if text.len() != 1 {
        return None;
    }
    with_font(face, |dc| {
        let mut index = 0u16;
        // SAFETY: one character in, room for one glyph index out.
        let found = unsafe {
            GetGlyphIndicesW(
                dc,
                PCWSTR(text.as_ptr()),
                1,
                &mut index,
                GGI_MARK_NONEXISTING_GLYPHS,
            )
        };
        (found == 1).then_some(index != 0xFFFF)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_icon_fonts_together_know_which_glyphs_a_page_can_draw() {
        // Setting (the gear, U+E713) is in every version of both; U+F8FF is in none.
        let (gear, none) = (
            char::from_u32(0xE713).unwrap(),
            char::from_u32(0xF8FF).unwrap(),
        );
        assert_eq!(icon_fonts_have(gear), Some(true));
        assert_eq!(icon_fonts_have(none), Some(false));
        // A character outside the basic plane: not asked.
        assert_eq!(icon_fonts_have(char::from_u32(0x1F600).unwrap()), None);
    }

    #[test]
    fn families_are_found_by_any_name_and_missing_ones_are_not() {
        assert!(font_family_exists("Arial"));
        // Ships with every Windows 10 and 11; GDI calls it 微软雅黑 on a Chinese system.
        assert!(font_family_exists("Microsoft YaHei"));
        assert!(!font_family_exists("PecoFence Font That Does Not Exist"));
        assert!(!font_installed("PecoFence Font That Does Not Exist"));
    }

    #[test]
    fn the_family_list_has_each_family_once_without_its_weights() {
        let listed = [
            "Segoe UI",
            "Segoe UI Semibold",
            "Segoe UI Light",
            "@Microsoft YaHei",
            "Microsoft YaHei",
            "microsoft yahei",
            "微软雅黑",
            "微软雅黑 Light",
            "Arial Black",
            "Arial",
            "Bahnschrift SemiBold SemiConden",
            "Malgun Gothic",
            "Malgun Gothic Semilight",
            "Segoe UI Emoji",
            "",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            tidy_families(listed),
            [
                "Arial",
                "Malgun Gothic",
                "Microsoft YaHei",
                "Segoe UI",
                "Segoe UI Emoji",
                "微软雅黑",
            ]
        );
        // The installed list: sorted, and has the fonts every Windows 10 and 11 ships.
        let all = families();
        assert!(all.iter().any(|f| f == "Arial"), "{all:?}");
        assert!(!all.iter().any(|f| f.starts_with('@')));
        assert!(!all.iter().any(|f| f.eq_ignore_ascii_case("Wingdings")));
    }

    #[test]
    fn the_icon_font_knows_which_glyphs_it_has() {
        // Setting (the gear) is in every version of both icon fonts; U+F8FF, the last
        // private-use code point, is in none.
        assert!(icon_font_has('\u{E713}'));
        assert!(!icon_font_has('\u{F8FF}'));
    }
}
