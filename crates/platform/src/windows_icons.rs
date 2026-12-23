//! The icons of File Explorer's own menu on Windows 11: dark lines with a part in blue. They are in
//! no font. Windows keeps them as SVG files, one per command (`windows.cut.svg`), in a folder of
//! File Explorer's, and PecoFence reads them there, so its menus have the very same pictures and
//! ships none of them. A thread draws them once per size and colour mode; a menu that opens
//! before that, and a row whose file is not there (the folder is not in Microsoft's
//! documentation), has the icon font's glyph.

use crate::bindings::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use windows_core::{Interface, Result};

/// Width, height and that many top-down BGRA pixels, colour premultiplied by alpha.
type Picture = (u32, u32, Vec<u8>);

/// A glyph of the icon font and the file, without `.svg`, that stands for it.
pub type Files = &'static [(char, &'static str)];

#[derive(Default)]
struct Icons {
    files: Files,
    /// By icon size in pixels and dark: empty while they are being drawn.
    sizes: HashMap<(i32, bool), HashMap<char, Picture>>,
}

static ICONS: Mutex<Option<Icons>> = Mutex::new(None);

fn icons() -> MutexGuard<'static, Option<Icons>> {
    ICONS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Draws the icons `files` for the monitors there are, on a thread of its own. Before this call
/// no menu has any.
pub fn start(files: Files) {
    icons().get_or_insert_default().files = files;
    prepare();
}

/// The menus' look or colour mode is another one from now on: its icons are drawn.
pub(crate) fn prepare() {
    if icons().is_none() || !crate::tray::windows_11_menus() {
        return;
    }
    let sizes: HashSet<i32> = crate::monitors::enumerate()
        .iter()
        // SAFETY: plain FFI call.
        .map(|m| unsafe { GetSystemMetricsForDpi(SM_CXSMICON, m.dpi) })
        .collect();
    sizes
        .into_iter()
        .for_each(|px| ask(px, crate::tray::dark_menus()));
}

/// Windows' icon for `glyph`, `px` pixels large, when it is drawn already. A size nobody has
/// asked for is drawn for the next menu.
pub(crate) fn picture(glyph: char, px: i32) -> Option<Picture> {
    let dark = crate::tray::dark_menus();
    if let Some(drawn) = icons().as_ref()?.sizes.get(&(px, dark)) {
        return drawn.get(&glyph).cloned();
    }
    ask(px, dark);
    None
}

fn ask(px: i32, dark: bool) {
    let files = match icons().as_mut() {
        Some(icons) if !icons.sizes.contains_key(&(px, dark)) => {
            icons.sizes.insert((px, dark), HashMap::new());
            icons.files
        }
        _ => return,
    };
    let _ = std::thread::Builder::new()
        .name("menu icons".into())
        .spawn(move || {
            let started = std::time::Instant::now();
            let folder = folder(dark);
            let svgs: Vec<(char, Vec<u8>)> = (files.iter())
                .filter_map(|(c, name)| {
                    Some((*c, std::fs::read(folder.join(format!("{name}.svg"))).ok()?))
                })
                .collect();
            let drawn = draw(&svgs, px);
            tracing::info!(
                px,
                dark,
                icons = files.len(),
                files = svgs.len(),
                error = format_args!(
                    "0x{:08X}",
                    drawn.as_ref().map_or_else(|e| e.code().0, |_| 0)
                ),
                drawn = drawn.as_ref().map_or(0, HashMap::len),
                ms = started.elapsed().as_millis() as u64,
                "menu icons: Windows' own files drawn; a row without one has the icon font's glyph"
            );
            if let (Ok(drawn), Some(icons)) = (drawn, icons().as_mut()) {
                icons.sizes.insert((px, dark), drawn);
            }
        });
}

fn folder(dark: bool) -> PathBuf {
    let theme = if dark { "theme-dark" } else { "theme-light" };
    // Another folder for the desktop test of a Windows without the files (icon-menu-no-files).
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("PECOFENCE_TEST_MENU_ICONS") {
        return PathBuf::from(folder).join(theme);
    }
    PathBuf::from(crate::crashlog::windows_dir())
        .join(r"SystemApps\MicrosoftWindows.Client.FileExp_cw5n1h2txyewy")
        .join(r"FileExplorerExtensions\Assets\images\contrast-standard")
        .join(theme)
}

/// Draws each document `px` pixels large with Direct2D's software renderer. One that Direct2D
/// cannot read is left out.
fn draw(svgs: &[(char, Vec<u8>)], px: i32) -> Result<HashMap<char, Picture>> {
    let target = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: px,
            biHeight: -px,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let all = RECT {
        right: px,
        bottom: px,
        ..Default::default()
    };
    let size = D2D_SIZE_F {
        width: px as f32,
        height: px as f32,
    };
    let mut drawn = HashMap::new();
    // SAFETY: COM and GDI objects made here and used on this thread alone; `bits` is the
    // bitmap's px*px pixels of 4 bytes, read after Direct2D and GDI have ended; the bitmap and
    // its DC outlive the target bound to them; a stream copies the bytes it is given.
    unsafe {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dc_target = factory.CreateDCRenderTarget(&target)?;
        let context: ID2D1DeviceContext5 = dc_target.cast()?;
        let dc = CreateCompatibleDC(None);
        let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS as u32, &mut bits, None, 0);
        let before = SelectObject(dc, HGDIOBJ(dib.0));
        for (glyph, svg) in svgs.iter().filter(|_| !bits.is_null()) {
            let Some(stream) = SHCreateMemStream(Some(svg)) else {
                continue;
            };
            if dc_target.BindDC(dc, &all).is_err() {
                continue;
            }
            context.BeginDraw();
            context.Clear(None);
            let document = context.CreateSvgDocument(&stream, size);
            if let Ok(document) = &document {
                context.DrawSvgDocument(document);
            }
            if context.EndDraw(None, None).is_ok() && document.is_ok() {
                let _ = GdiFlush();
                let len = (px * px * 4) as usize;
                let pixels = core::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
                drawn.insert(*glyph, (px as u32, px as u32, pixels));
            }
        }
        SelectObject(dc, before);
        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(dc);
    }
    Ok(drawn)
}

#[cfg(test)]
mod tests {
    /// A document comes out in its own colours, premultiplied, and one that is no SVG is left
    /// out without taking the others with it.
    #[test]
    fn a_document_is_drawn_in_its_colours_and_a_broken_one_is_left_out() {
        let blue = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#0078D4" d="M0 0h8v16H0z"/></svg>"##;
        let svgs = [('a', b"no svg".to_vec()), ('b', blue.to_vec())];
        let drawn = super::draw(&svgs, 24).unwrap();
        assert_eq!(drawn.keys().collect::<Vec<_>>(), [&'b']);
        let (w, h, pixels) = &drawn[&'b'];
        assert_eq!((*w, *h, pixels.len()), (24, 24, 24 * 24 * 4));
        assert_eq!(pixels[..4], [0xD4, 0x78, 0x00, 0xFF]);
        assert_eq!(pixels[23 * 4..24 * 4], [0; 4]);
    }
}
