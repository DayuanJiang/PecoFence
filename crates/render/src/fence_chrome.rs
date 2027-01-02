//! Draws the fence "chrome" (backdrop, title bar, divider, stroke) and the icon grid content.
//!
//! Liquid Glass shares its rounded geometry with the compositor clip and header controls.

use crate::backdrop::Image;
use crate::bitmaps::BitmapCache;
use crate::control_look as look;
use crate::gpu_bindings as b;
use crate::name_pictures::{Drawn, NameEdge, NamePictures, NameText, halo_ways};
use crate::painted::{PaintClip, Part, Records};
use crate::panel::Clip;
use crate::text::TextLayouts;
use crate::text_shadow::{ShadowTexts, ShadowsAhead, TextShadow, TextShadows};
use crate::theme::{TextFx, Theme, font_display, font_small, font_text, lerp, with_alpha};
use pecofence_platform::shell::CloudMark;
use pecofence_plugin_host::view::{Canvas, Chart, Span};
use std::borrow::Cow;
use std::cell::{Cell, Ref, RefCell};
use std::mem::ManuallyDrop;
use std::rc::Rc;
use windows_canvas::{
    Brush, ColorF, DrawingSession, Ellipse, FontWeight, GradientStop, Matrix3x2, Paint,
    ParagraphAlignment, Rect, RoundedRect, TextAlignment, TextFormat, TextLayout, Vector2,
    WordWrapping,
};
use windows_core::{Interface, Result};

#[path = "box_edit.rs"]
mod box_edit;
#[path = "canvas.rs"]
mod canvas;
#[path = "cells.rs"]
mod cells;
#[path = "chart.rs"]
mod chart;
#[path = "controls.rs"]
mod controls;
pub(crate) use controls::texts_on_fills;
pub use controls::{CONTROL_H, FIELD_PAD_X, FIELD_PAD_Y, OLD_FIELD_PAD_X, OLD_FIELD_PAD_Y};
#[path = "flex.rs"]
mod flex;
#[path = "pickers.rs"]
mod pickers;
pub use box_edit::{EditDraw, EditPlaced, caret_rect};
pub use pickers::{CalendarWords, PickerLook, PickerText};

/// Icon-label font: the system icon-title font (`SPI_GETICONTITLELOGFONT`, which carries
/// Settings › Accessibility › Text size, see `sysparams::icon_title_font`) with its
/// measured line height, so the cell grid grows with the text like the desktop's does. List
/// and Details rows use the same font on one line, like Explorer's rows.
struct LabelFont {
    format: TextFormat,
    /// Single-line, vertically centred, for list rows and column headers.
    row: TextFormat,
    /// Same, right-aligned (size column).
    row_right: TextFormat,
    family: String,
    size: f32,
    weight: i32,
    /// Height of one text line in DIPs (16 for the default 12 px).
    line_h: f32,
}

/// Line height of the built-in 12 px label font, and the fallback when measuring fails.
pub const DEFAULT_LABEL_LINE_H: f32 = 16.0;
/// Horizontal breathing room inside each icon cell. A wider gutter keeps neighbouring
/// multi-line CJK labels from visually running together in narrow panes.
pub const ICON_LABEL_SIDE_INSET: f32 = 8.0;
/// The room a name keeps when the wider box shows more of it (`text::fit_lines_wider`): the
/// whole name where the usual box cuts it, or one line in place of two (「README.md」, six
/// 12 px CJK glyphs). 74 DIPs in the 80 DIP cell of 48 px icons, a little more than the 71 px
/// the Windows desktop gives a name on its 76 px grid; the hover and selection plate is inset
/// 2 DIPs, so the name stays 1 DIP inside it.
pub const ICON_LABEL_SIDE_INSET_WIDE: f32 = 3.0;
/// A fence that scrolls keeps this strip along its right edge clear of names, values and
/// hover / selection plates (DIPs): the resting thumb sits in it, 5 to 7 DIPs from the edge.
pub const SCROLL_STRIP: f32 = 8.0;
/// Left edge (DIPs from the plate's edge) the texts of a fence share: the title, a note's,
/// clock's or script's lines, the row icons of the list and details views and the captions of
/// date groups. The first icon column starts there too (`GridMetrics`).
pub const TEXT_LEFT: f32 = 16.0;

/// Titles and tab captions at the four title sizes (12 / 14 / 16 / 18 px), rebuilt when a
/// theme names its own title font.
struct TitleFonts {
    titles: [TextFormat; 4],
    /// Same face, size and weight as standalone titles, centred inside their controls.
    tabs: [TextFormat; 4],
    /// The left tab column's resting captions: regular weight, leading (the shown tab uses
    /// the title format).
    tab_lists: [TextFormat; 4],
    /// A docked fence's name on its strip: from top to bottom, centred.
    strip: TextFormat,
    face: Option<String>,
    weight: i32,
    /// Widths of titles measured in `titles` (`title_width`), by size and text: a title row
    /// drawn again asks for the same one, and a measurement lays the text out.
    widths: RefCell<std::collections::HashMap<(u8, String), f32>>,
}

/// A note or script fence's text at one 文字大小: the lines, and the glyphs (check mark, open
/// arrow) that grow with them.
struct ToolText {
    body: TextFormat,
    /// The same, bold (a cell of a row of cells).
    bold: TextFormat,
    glyph: TextFormat,
    /// A button's icon glyph of a row of cells (Segoe Fluent Icons), from the left.
    icon: TextFormat,
    /// The size over the normal 14 DIPs: check boxes, gaps and the arrow scale by it.
    k: f32,
}

/// The clock's formats at `time` / `date` DIPs.
struct ClockFonts {
    time: f32,
    date: f32,
    time_format: TextFormat,
    date_format: TextFormat,
}

pub struct FenceChrome {
    title_fonts: RefCell<TitleFonts>,
    count_format: TextFormat,
    label_font: RefCell<LabelFont>,
    glyph_format: TextFormat,
    /// Header sort indicator (8 px chevron).
    sort_glyph_format: TextFormat,
    /// Empty-state text: Body 14, top-aligned (Explorer "This folder is empty.").
    empty_format: TextFormat,
    /// 14 px Fluent glyph beside the title (portal folder icon).
    title_glyph_format: TextFormat,
    /// "按时间分组" section captions: Caption 12 / 600, leading, vertically centred.
    group_format: TextFormat,
    /// Tab match badge number: 11 / 600, centred.
    badge_format: TextFormat,
    /// 智能栅栏: the 10 px magnifier over the lower right of the folder glyph.
    folder_badge_format: TextFormat,
    /// 筛选's tag: the text, 13 px, leading.
    tag_format: TextFormat,
    /// Note and script fence lines (便签与待办, 脚本栅栏) at each 文字大小: leading, wrapped.
    tool_text: [ToolText; 4],
    /// A script fence's footer: Caption 12, leading, top-aligned.
    note_footer_format: TextFormat,
    /// 时钟与日期: the time (Display 40 / Light) and the date line (Body 14) at the size of a new
    /// clock, which the text sizes are measured with.
    clock_time_format: TextFormat,
    clock_date_format: TextFormat,
    /// The clock's time and date formats at the sizes drawn last, the latest first: clocks of
    /// different sizes (plugin clocks too) each keep theirs.
    clock_fonts: RefCell<Vec<ClockFonts>>,
    /// Plugin rows in a size or weight of their own: their formats by (DIPs, bold, the
    /// display face of a `fit` row), the latest first.
    row_fonts: RefCell<Vec<((u32, bool, bool), TextFormat)>>,
    /// The blurred masks of a theme's soft text shadow, shared by all fences.
    text_shadows: RefCell<TextShadows>,
    /// The names of the icons as pictures (`name_pictures`), for all fences together.
    name_pictures: RefCell<NamePictures>,
    /// The icon face in the sizes buttons ask for (a glyph of its own size), by 64ths of a
    /// DIP, the latest first.
    glyph_fonts: RefCell<Vec<(u32, TextFormat)>>,
    /// Labels and row names shaped for an earlier frame, shared by all fences.
    text_layouts: RefCell<TextLayouts>,
    /// Where the drawing that runs drew the text of the box that is typed in, and where that
    /// box's row stands, shown or not: the fence takes both after its drawing (`take_edit`).
    edit_placed: RefCell<Option<EditPlaced>>,
    edit_row: std::cell::Cell<Option<(usize, Rect)>>,
    /// The rows of the note laid out last, with the key of what they were laid out from
    /// (`note_rows`). A redraw asks for a note's rows twice (its height, then the drawing) and
    /// the caret of a note that is being edited redraws it twice a second: a note of 300
    /// lines took 18 ms for each of those draws on the test box.
    note_rows_cache: RefCell<Option<(u64, Rc<(Vec<NoteRow>, f32)>)>>,
    /// The containers of light plugins' views: their texts and boxes kept between frames.
    flex: RefCell<flex::FlexCache>,
    /// The shapes and outlines of light plugins' canvases, kept between frames.
    canvas: RefCell<canvas::CanvasCache>,
}

/// A "按时间分组" section header band in surface DIPs (already scrolled; for rows already
/// offset below the fixed column header, like the rows themselves).
pub struct GroupHeaderDraw<'a> {
    pub y: f32,
    pub h: f32,
    pub text: &'a str,
}

/// A wallpaper crop for one fence. The bitmap is uploaded once per `key` (a per-window cache
/// key the owner invalidates whenever the crop changes) and stretched over `height` DIPs: the
/// surface height at rest, the taller end of a height animation while one runs — the moving
/// bottom edge then reveals or conceals finished pixels instead of re-cropping per frame.
#[derive(Clone, Copy)]
pub struct BackdropCrop<'a> {
    pub image: &'a Image,
    pub key: &'a str,
    /// DIP size the crop covers, from the window's top left (wider or taller than the surface
    /// while the window shrinks or grows).
    pub width: f32,
    pub height: f32,
}

/// What to paint behind the fence content.
pub enum Backdrop<'a> {
    /// Solid fallback colour from the theme.
    Solid,
    /// A pre-blurred, pre-tinted crop of the wallpaper (any size; stretched to the fence).
    MicaLike(BackdropCrop<'a>),
    /// A pre-blurred acrylic crop of the wallpaper plus the DPI scale (for 1:1 grain tiling).
    Glass(BackdropCrop<'a>, f32),
    /// GPU-resident wallpaper and geometry-only displacement map.
    GpuGlass {
        material: &'a RefCell<crate::gpu_glass::GpuGlass>,
        wallpaper: &'a Rc<Vec<crate::MonitorBackdrop>>,
        rect: [i32; 4],
        scale: f32,
        /// A live wallpaper frame for this monitor: it replaces the still wallpaper.
        live: Option<crate::gpu_glass::LiveGlass<'a>>,
    },
    /// DWM paints the material (system Acrylic); only a light tint layer is drawn here.
    SystemMaterial,
}

/// One icon cell to draw, in content-local DIPs (already scrolled).
#[derive(Clone, Copy)]
pub struct ItemCell<'a> {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub icon_key: &'a str,
    pub icon: Option<&'a Image>,
    pub label: &'a str,
    /// PointerOver fill alpha 0..=1 (SubtleFillColorSecondary fades over 83 ms).
    pub hover: f32,
    /// Selection fill / stroke alpha 0..=1 (fades over 83 ms on select / deselect).
    pub selection: f32,
    /// Button held on this item: SubtleFillColorTertiary on top (WinUI ListViewItem pressed).
    pub pressed: bool,
    /// Keyboard cursor item after keyboard navigation: WinUI focus visual (2 px + 1 px ring).
    pub focused: bool,
    pub dimmed: bool,
    /// Icon extraction failed for good: draw a generic document glyph, not a loading tile.
    pub failed: bool,
    /// A folder being hovered by a drag: Explorer's drop highlight (selection look), alpha
    /// 0..=1 (fades over 83 ms).
    pub drop_target: f32,
    /// Whole-cell opacity 0..=1: an item fading in after it appeared or fading out after it
    /// was removed (layout motion). State layers are skipped below 1.
    pub alpha: f32,
    /// Icon bitmap opacity 0..=1 while it cross-fades in over the loading tile (167 ms).
    pub icon_alpha: f32,
    /// The mark of a cloud file on its icon, and whether it stands beside a shortcut's arrow
    /// (see `draw_item_icon`).
    pub cloud: Option<(CloudMark, bool)>,
    /// The selected / focused item's full name (Windows desktop: the focused icon's label
    /// unfolds past the two-line limit, overlapping the row below). Painted last.
    pub full_label: Option<(&'a str, u32)>,
    /// Room on each side of the name inside the cell, the one it was fitted with
    /// (`ICON_LABEL_SIDE_INSET`, or `ICON_LABEL_SIDE_INSET_WIDE`).
    pub label_inset: f32,
}

/// Which details column a header caption / sort indicator refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeaderColumn {
    Name,
    Date,
    Type,
    Size,
}

/// Column x/width split used by the details view (mirrors the app's `DetailColumns`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowColumns {
    pub name_x: f32,
    pub name_w: f32,
    pub date: Option<(f32, f32)>,
    pub type_: Option<(f32, f32)>,
    pub size: Option<(f32, f32)>,
}

/// One row of the List / Details view, in content DIPs (already scrolled, below the header).
pub struct RowCell<'a> {
    pub y: f32,
    pub h: f32,
    pub icon_key: &'a str,
    pub icon: Option<&'a Image>,
    pub name: &'a str,
    pub date: &'a str,
    pub type_name: &'a str,
    pub size: &'a str,
    pub hover: f32,
    pub selection: f32,
    pub pressed: bool,
    pub focused: bool,
    pub dimmed: bool,
    pub failed: bool,
    /// Drop-target highlight alpha 0..=1 (see [`ItemCell::drop_target`]).
    pub drop_target: f32,
    /// Whole-row opacity (see [`ItemCell::alpha`]).
    pub alpha: f32,
    /// Icon cross-fade (see [`ItemCell::icon_alpha`]).
    pub icon_alpha: f32,
    /// The mark of a cloud file (see [`ItemCell::cloud`]).
    pub cloud: Option<(CloudMark, bool)>,
}

/// Overlay scrollbar in content DIPs (WinUI ScrollBar). `width` runs 2 (resting indicator)
/// to 6 DIP (expanded, pointer near the bar or dragging it) and `alpha` 0..=1 fades the whole
/// bar (inactive-scrollbar rule); `parts` 0..=1 reveals the expanded state's 12 DIP track fill
/// and the two arrow buttons at its ends. All are sampled from client tweens by the caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarDraw {
    pub thumb_y: f32,
    pub thumb_h: f32,
    pub width: f32,
    pub alpha: f32,
    /// Track fill + arrow buttons opacity (83 ms with the expand / contract).
    pub parts: f32,
    /// Vertical extent of the bar (top of the scrollable band, its height): the track fill
    /// spans it, the buttons sit at its ends, the thumb travels between them.
    pub band_top: f32,
    pub band_h: f32,
    /// PointerOver fill alpha of the up / down button.
    pub arrow_hover: [f32; 2],
    /// The up / down button is held (RepeatButton pressed).
    pub arrow_pressed: [bool; 2],
}

impl ScrollbarDraw {
    pub const REST_WIDTH: f32 = 2.0;
    pub const EXPANDED_WIDTH: f32 = 6.0;
    /// WinUI ScrollBarSize: the expanded track's width.
    pub const BAR_W: f32 = 12.0;
    /// Height of each arrow RepeatButton at the ends of the track.
    pub const BUTTON_H: f32 = 12.0;
    /// Segoe Fluent Icons CaretUpSolid8 / CaretDownSolid8 (ScrollBar arrow glyphs).
    const ARROW_UP: &'static str = "\u{EDDB}";
    const ARROW_DOWN: &'static str = "\u{EDDC}";
    /// Arrow glyph scale while its button is pressed (ScrollBarButtonArrowScalePressed).
    const ARROW_SCALE_PRESSED: f32 = 0.875;

    /// Left edge of a thumb `width` DIPs wide inside a surface `total_w` wide: the thumb keeps
    /// its centre on the 12 DIP track's centre line, 6 DIP from the right edge (the track and
    /// the arrow buttons span `total_w - 12 .. total_w`), so 2 DIP sits at `total_w - 7` and
    /// 6 DIP at `total_w - 9` — WinUI scales the thumb about its centre inside the track.
    pub fn thumb_x(total_w: f32, width: f32) -> f32 {
        total_w - ScrollbarDraw::BAR_W / 2.0 - width / 2.0
    }
}

pub struct RowsDraw<'a> {
    pub rows: &'a [RowCell<'a>],
    /// Section headers interleaved with the rows (drawn in the scrolling band).
    pub group_headers: &'a [GroupHeaderDraw<'a>],
    pub columns: RowColumns,
    pub icon_size: f32,
    /// 0 for the List layout (no header).
    pub header_h: f32,
    pub sort_column: Option<HeaderColumn>,
    pub sort_descending: bool,
    /// Per-column hover fill alpha (0..=1); absent = 0.
    pub header_hover: &'a [(HeaderColumn, f32)],
    /// Header cell with the button held (fires on release, like a Win32 header control).
    pub header_pressed: Option<HeaderColumn>,
    pub scrollbar: Option<ScrollbarDraw>,
    /// The text of an empty fence and how strongly it shows (0..=1, see `ContentDraw`).
    pub empty_text: Option<(&'a str, f32)>,
    /// The content height (DIPs) `empty_text` is placed by when that is not the present one:
    /// the height the fence had while it was empty. A fence of automatic height grows under
    /// arriving icons, and the text that fades out stays where it stood.
    pub empty_text_height: Option<f32>,
    /// A clickable row under `empty_text` (「启动 Everything」).
    pub empty_action: Option<EmptyAction<'a>>,
    /// Fence-wide drop wash + accent ring alpha 0..=1 (a drag hovers the fence itself).
    pub drop_highlight: f32,
    pub marquee: Option<Rect>,
    /// Insertion caret (accent bar) while an internal drag reorders the rows, and its alpha.
    pub insert_caret: Option<Rect>,
    pub insert_caret_alpha: f32,
    /// 0 = accent selection (active window), 1 = neutral grey (another window is active).
    pub selection_inactive: f32,
    /// The rows end here (surface DIPs): 「调整大小时按整行整列对齐」 leaves the height under
    /// the whole rows empty. `f32::INFINITY` = the surface's bottom.
    pub rows_bottom: f32,
    /// Hover and selection plates end here (surface DIPs): a fence that scrolls keeps
    /// `SCROLL_STRIP` clear for the thumb. `f32::INFINITY` = no limit.
    pub plates_right: f32,
    /// Rows are gliding to other places (as in `ContentDraw`).
    pub gliding: bool,
}

/// Pixel snapping for hairlines. The panel applies a uniform DIP→px scale, so a 1 DIP stroke
/// at a .5 DIP offset smears over two device pixels at 125 / 150 %; Explorer's hairlines are
/// exactly one device pixel, layout-rounded to the grid at every DPI.
#[derive(Clone, Copy, Debug)]
struct Px {
    scale: f32,
}

impl Px {
    fn new(scale: f32) -> Self {
        Self {
            scale: if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            },
        }
    }

    /// One hairline in DIPs: 1 device px up to 175 %, 2 px from 200 % (a 1 epx XAML border).
    fn hair(self) -> f32 {
        self.scale.floor().max(1.0) / self.scale
    }

    /// Snaps a DIP coordinate to the device-pixel grid.
    fn snap(self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }

    /// Snaps every edge of `r` to the grid, then insets by half a hairline so a `hair()`-wide
    /// stroke covers whole pixels.
    fn stroke_rect(self, r: Rect) -> Rect {
        let h = self.hair() / 2.0;
        let (l, t, rr, b) = (
            self.snap(r.left) + h,
            self.snap(r.top) + h,
            self.snap(r.right) - h,
            self.snap(r.bottom) - h,
        );
        Rect {
            left: l,
            top: t,
            right: rr.max(l),
            bottom: b.max(t),
        }
    }

    /// A rounded hairline ring inside `r` with the given outer corner radius.
    fn ring(self, r: Rect, radius: f32) -> RoundedRect {
        RoundedRect::uniform(self.stroke_rect(r), (radius - self.hair() / 2.0).max(0.0))
    }
}

/// Where a text with GDI's advances (`FenceChrome::layout_typed`) starts: the whole pixel
/// nearest to (`x`, `y`). Direct2D puts each glyph of such a text on a whole pixel. From
/// an origin on a half pixel (a box's text 27 DIPs in at 150 %) every glyph stands on a half
/// pixel give or take the rounding of its advance, and which pixel it then takes depends on
/// where DirectComposition put the surface in its texture: two draws of one text came out
/// with words a pixel apart.
fn typed_origin(px: Px, x: f32, y: f32) -> Vector2 {
    Vector2::new(px.snap(x), px.snap(y))
}

/// Per-fence look: colour wash, title colour and size (Fences per-fence appearance).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FenceStyle {
    pub tint: Option<ColorF>,
    /// The tint washes only the title row.
    pub tint_title_only: bool,
    pub title_color: Option<ColorF>,
    /// 0 = small (12), 1 = normal (14), 2 = large (16), 3 = extra large (18).
    pub title_size: u8,
    /// Title position in the row (the global 标题对齐 setting).
    pub title_align: pecofence_core::TitleAlign,
    /// Width in DIPs of the left tab column (标签栏位置 → 左侧, two or more tabs). The column
    /// is the fence's title bar, so there is no title row; 0 = the tabs, if any, run along the
    /// title row.
    pub tab_rail: f32,
    /// No item count on a rolled title and no roll chevron (the global
    /// 「隐藏标题栏右侧的项目数和折叠箭头」 setting).
    pub hide_count_and_chevron: bool,
    /// The collapse chevron of the left tab column sits above the rows instead of under them
    /// (see [`TitleDeco::rail_chevron_box`]).
    pub rail_chevron_first: bool,
    /// The title row stands along the bottom edge and the plate above it (a 向上展开 fence
    /// that opened upward): the row is drawn as at the top, shifted down ([`title_row_dy`]),
    /// a folded row is cut off at the bottom, and the chevron points the other way.
    pub title_below: bool,
    /// The fence is docked at this edge of the screen: what is drawn lies over the desktop's
    /// icons, and the chevron points to the edge.
    pub dock: Option<pecofence_core::HorizontalAnchor>,
    /// The strip of a docked fence is drawn, not the fence.
    pub strip: Option<StripLook>,
}

/// Width (DIPs) of the strip of a fence docked at a side edge of the screen: the desktop's
/// icons begin 22 DIPs from it.
pub const DOCK_STRIP_W: f32 = 20.0;
/// Its height: as much as the name needs, within these.
pub const DOCK_STRIP_H: std::ops::RangeInclusive<f32> = 48.0..=140.0;
/// The room above and below the name on it.
const DOCK_STRIP_PAD: f32 = 10.0;
/// How much of the shown tab's fill a strip of clear glass has all over it.
const STRIP_WASH: f32 = 0.45;
/// Between the strips and the fence that is open beside them.
pub const DOCK_GAP: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StripLook {
    /// The strip lies at the right edge of the screen; its corners there are square.
    pub right: bool,
}

/// Stands upright in a name that runs from top to bottom: Chinese, Japanese, Korean.
fn upright(c: char) -> bool {
    c >= '\u{2E80}'
}

/// How far down a title row at the bottom is drawn, in DIPs: a whole number of device pixels,
/// the one the app's hit tests subtract (the surface's height less the row's, each rounded to
/// pixels). 0 for a row at the top.
pub fn title_row_dy(style: FenceStyle, theme: &Theme, scale: f32, height: f32) -> f32 {
    if !style.title_below {
        return 0.0;
    }
    ((height * scale).round() - (theme.title_height * scale).round()).max(0.0) / scale
}

/// The session's transform moved down for a title row at the bottom, put back when this goes.
struct RowShift<'a, 'b> {
    session: &'a DrawingSession<'b>,
    saved: Matrix3x2,
}

impl<'a, 'b> RowShift<'a, 'b> {
    fn new(session: &'a DrawingSession<'b>, dy: f32) -> Option<Self> {
        (dy != 0.0).then(|| {
            let saved = session.transform();
            session.set_transform(&(Matrix3x2::translation(0.0, dy) * saved));
            Self { session, saved }
        })
    }
}

impl Drop for RowShift<'_, '_> {
    fn drop(&mut self) {
        self.session.set_transform(&self.saved);
    }
}

/// Left tab column metrics (DIPs): the free strip above the first tab (a handle to drag the
/// fence by), each tab row's height, its inset from the window's left edge and from the
/// divider, and the room under the last tab that holds the collapse chevron. Collapsed to the
/// column the fence has no chevron (a tab click expands it): the last tab keeps the top strip's
/// room under it.
pub const RAIL_TOP: f32 = 8.0;
pub const RAIL_ROW_H: f32 = 32.0;
pub const RAIL_ROW_INSET: f32 = 4.0;
pub const RAIL_ROW_RIGHT: f32 = 6.0;
pub const RAIL_BOTTOM: f32 = 44.0;
pub const RAIL_COLLAPSED_BOTTOM: f32 = RAIL_TOP;
/// The middle of the first tab of the column. What 筛选 has in the row beside the column stands
/// on the same line.
pub const RAIL_MIDDLE: f32 = RAIL_TOP + RAIL_ROW_H * 0.5;

/// Title-row decorations of a single title: a folder portal's folder glyph before the title
/// and, once the portal has navigated into a subfolder, an "up" button (the folder glyph itself,
/// or one at the far left while the glyph is hidden); after the folder glyph's slot, the Task
/// View glyph of a fence that shows on some virtual desktops only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TitleDeco {
    pub folder_icon: bool,
    pub up_button: bool,
    /// 智能栅栏: the folder glyph carries a magnifier badge (a saved search, as Windows' Saved
    /// Searches and Outlook's Search Folders show it) and is no button.
    pub search_glyph: bool,
    pub desktop_icon: bool,
    /// 锁定位置和大小: the lock glyph's slot before the chevron's box is kept free
    /// ([`TitleDeco::LOCK_W`]); an unlocked fence gives its title that room.
    pub locked: bool,
    /// The view button's place before the lock glyph's slot is kept free, also while the
    /// button is not drawn ([`TitleDeco::VIEW_W`], GitHub #310): in every fence of icons.
    pub view: bool,
}

/// Lock (Segoe Fluent E72E): the glyph of a fence whose position and size are locked, shown
/// before the chevron while the pointer is over the fence.
pub const LOCK_GLYPH: &str = "\u{E72E}";

/// The view button of an icon fence's title row (GitHub #310): a 28 DIP button before the lock
/// glyph's slot and the chevron that switches the fence between icons and a list. It is drawn
/// while the pointer is over the fence; its place is kept free ([`TitleDeco::view`]). The app
/// says where it is and how it looks now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewButton {
    /// Its box (DIPs), as the app hit-tests it.
    pub rect: Rect,
    /// The view a click switches to: [`VIEW_LIST_GLYPH`] or [`VIEW_ICONS_GLYPH`].
    pub glyph: &'static str,
    /// Shown while the pointer is over the fence (83 ms).
    pub alpha: f32,
    /// Hover fill / pressed.
    pub hover: f32,
    pub pressed: bool,
}

/// BulletedList (Segoe Fluent E8FD): the view button of a fence that shows icons.
pub const VIEW_LIST_GLYPH: &str = "\u{E8FD}";
/// ViewAll (Segoe Fluent E8A9, the glyph of the fence menu's 视图 row): the view button of a
/// fence that shows a list or details.
pub const VIEW_ICONS_GLYPH: &str = "\u{E8A9}";

/// Interaction state of the title row, sampled per draw: fade alphas (0..=1) from the app's
/// client tweens plus the instant pressed flags (WinUI swaps pressed brushes at KeyTime 0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TitleState {
    /// Title-row reveal ("title on hover"): 0 leaves only glass and rim.
    pub title: f32,
    /// The title row is hovered: full-row pill (single-title fences) and the chevron reveal.
    pub hover: f32,
    /// Up button (portal) hover fill / pressed.
    pub up_hover: f32,
    pub up_pressed: bool,
    /// Roll-up chevron hover fill / pressed.
    pub chevron_hover: f32,
    pub chevron_pressed: bool,
    /// Rolled item-count caption.
    pub count: f32,
    /// Another fence is being dragged over this title (drop here to merge it as a tab): the
    /// accent wash + ring alpha, 83 ms in / 167 ms out.
    pub merge_hint: f32,
    /// Title-on-hover fold: the plate (glass, tint, rim) starts this many DIPs below the
    /// window top, so a resting fence begins at its content; 0 once the title row is shown.
    pub plate_top: f32,
    /// Where `plate_top` comes to rest when the title row's glide is over (equal to it at rest).
    pub plate_top_rest: f32,
    /// How far a fully transparent fence (外观 → 全透明) has cleared its plate: 0 = drawn,
    /// 1 = no glass, tint or rim at all (the resting look away from the pointer).
    pub plate_clear: f32,
    /// A tab strip too wide for its room scrolls: where its pills are cut. None = it fits.
    pub strip_clip: Option<StripClip>,
    /// The lock glyph of a locked fence: shown while the pointer is over the fence (83 ms),
    /// dipping once when the lock refuses a drag.
    pub lock: f32,
    /// The title's name and glyph (a lone title's, or the shown tab's) just changed with the
    /// folder shown (into a subfolder, back up): 1 → 0 is the remainder of their fade-in, so
    /// they draw at alpha `1 - swap` while the icons cross-fade (83 ms linear), instead of
    /// cutting a frame ahead of them.
    pub swap: f32,
    /// The plate's top edge lies on the screen edge (a fence docked to the top): its top
    /// corners are square there, as a drawer's are at the edge it hangs from.
    pub edge_top: bool,
    /// The fence is open only by a hover expansion (1 while it peeks): a click on the chevron
    /// keeps it open, so the chevron stays the one of a rolled fence and turns when the click
    /// comes (1 → 0, 167 ms).
    pub peek: f32,
    /// The view button, where the row has one now.
    pub view: Option<ViewButton>,
}

/// The visible span of a scrolled tab strip (DIPs). An end with more pills behind it fades out
/// over `STRIP_FADE_W`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StripClip {
    pub left: f32,
    /// The right end beside the roll-up chevron.
    pub right: f32,
    /// The right end while the chevron and the view button are hidden (an expanded fence, the
    /// pointer away from it): the strip runs on under their places.
    pub rest_right: f32,
    /// Where the last pill ends: the right end fades while pills lie past it.
    pub content_right: f32,
    pub fade_left: bool,
}

/// Width (DIPs) of the fade at an end of a scrolled tab strip with more pills behind it.
pub const STRIP_FADE_W: f32 = 12.0;

/// Starts drawing a scrolled tab strip into a layer cut to `clip` (`title_h` tall) whose
/// opacity falls to 0 over `STRIP_FADE_W` at the ends with pills behind them. The right end
/// moves from `rest_right` to `right` as the chevron or the view button fades in (`chevron`
/// 0..=1). The returned brush must live until `pop_strip_fade` ends the layer.
fn push_strip_fade(
    session: &DrawingSession<'_>,
    clip: StripClip,
    title_h: f32,
    chevron: f32,
) -> Result<b::ID2D1Brush> {
    let right = clip.rest_right + (clip.right - clip.rest_right) * chevron.clamp(0.0, 1.0);
    let fade_right = clip.content_right > right + 0.5;
    let fade = (STRIP_FADE_W / (right - clip.left).max(1.0)).min(0.5);
    let opaque = ColorF::new(0.0, 0.0, 0.0, 1.0);
    let end = |hidden: bool| if hidden { ColorF::TRANSPARENT } else { opaque };
    let gradient = session.create_linear_gradient(
        Vector2::new(clip.left, 0.0),
        Vector2::new(right, 0.0),
        &[
            GradientStop::new(0.0, end(clip.fade_left)),
            GradientStop::new(fade, opaque),
            GradientStop::new(1.0 - fade, opaque),
            GradientStop::new(1.0, end(fade_right)),
        ],
    )?;
    let brush: b::ID2D1Brush = gradient.as_raw_brush().cast()?;
    let context: b::ID2D1DeviceContext = session.raw().cast()?;
    let params = b::D2D1_LAYER_PARAMETERS1 {
        contentBounds: b::D2D_RECT_F {
            left: clip.left,
            top: 0.0,
            right,
            bottom: title_h,
        },
        maskTransform: windows_numerics::Matrix3x2::identity(),
        opacity: 1.0,
        opacityBrush: ManuallyDrop::new(Some(brush.clone())),
        ..Default::default()
    };
    unsafe { context.PushLayer(&params, None::<&b::ID2D1Layer>) };
    drop(ManuallyDrop::into_inner(params.opacityBrush));
    Ok(brush)
}

/// `push_strip_fade` for a left tab column that scrolls: the rows are cut to `clip` (DIPs down
/// the column, `rail_w` wide) and fade out over `STRIP_FADE_W` at an end with rows behind it.
/// End it with `pop_strip_fade`.
fn push_rail_fade(
    session: &DrawingSession<'_>,
    clip: StripClip,
    rail_w: f32,
) -> Result<b::ID2D1Brush> {
    let fade_end = clip.content_right > clip.right + 0.5;
    let fade = (STRIP_FADE_W / (clip.right - clip.left).max(1.0)).min(0.5);
    let opaque = ColorF::new(0.0, 0.0, 0.0, 1.0);
    let end = |hidden: bool| if hidden { ColorF::TRANSPARENT } else { opaque };
    let gradient = session.create_linear_gradient(
        Vector2::new(0.0, clip.left),
        Vector2::new(0.0, clip.right),
        &[
            GradientStop::new(0.0, end(clip.fade_left)),
            GradientStop::new(fade, opaque),
            GradientStop::new(1.0 - fade, opaque),
            GradientStop::new(1.0, end(fade_end)),
        ],
    )?;
    let brush: b::ID2D1Brush = gradient.as_raw_brush().cast()?;
    let context: b::ID2D1DeviceContext = session.raw().cast()?;
    let params = b::D2D1_LAYER_PARAMETERS1 {
        contentBounds: b::D2D_RECT_F {
            left: 0.0,
            top: clip.left,
            right: rail_w,
            bottom: clip.right,
        },
        maskTransform: windows_numerics::Matrix3x2::identity(),
        opacity: 1.0,
        opacityBrush: ManuallyDrop::new(Some(brush.clone())),
        ..Default::default()
    };
    unsafe { context.PushLayer(&params, None::<&b::ID2D1Layer>) };
    drop(ManuallyDrop::into_inner(params.opacityBrush));
    Ok(brush)
}

/// A layer over `bounds` that leaves a clear disc of `radius` around `center`: what is drawn
/// inside stops short of a badge drawn there afterwards, over any title background (a fixed
/// ring colour smudged on tinted, Mica or glass titles). End it with `pop_strip_fade`.
fn push_cut_out(
    session: &DrawingSession<'_>,
    bounds: Rect,
    center: Vector2,
    radius: f32,
) -> Result<b::ID2D1Brush> {
    let opaque = ColorF::new(0.0, 0.0, 0.0, 1.0);
    let gradient = session.create_radial_gradient(
        center,
        radius,
        radius,
        &[
            GradientStop::new(0.0, ColorF::TRANSPARENT),
            GradientStop::new(0.82, ColorF::TRANSPARENT),
            GradientStop::new(1.0, opaque),
        ],
    )?;
    let brush: b::ID2D1Brush = gradient.as_raw_brush().cast()?;
    let context: b::ID2D1DeviceContext = session.raw().cast()?;
    let params = b::D2D1_LAYER_PARAMETERS1 {
        contentBounds: b::D2D_RECT_F {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        },
        maskTransform: windows_numerics::Matrix3x2::identity(),
        opacity: 1.0,
        opacityBrush: ManuallyDrop::new(Some(brush.clone())),
        ..Default::default()
    };
    unsafe { context.PushLayer(&params, None::<&b::ID2D1Layer>) };
    drop(ManuallyDrop::into_inner(params.opacityBrush));
    Ok(brush)
}

/// A layer over `bounds` that leaves the span `gap` (from, to; along x, or along y when
/// `vertical`) clear, with 1 DIP soft edges: what is drawn inside is not drawn under a tab that
/// is dragged over it. End it with `pop_strip_fade`.
fn push_span_gap(
    session: &DrawingSession<'_>,
    bounds: Rect,
    gap: (f32, f32),
    vertical: bool,
) -> Result<b::ID2D1Brush> {
    let (start, len) = if vertical {
        (bounds.top, bounds.height().max(1.0))
    } else {
        (bounds.left, bounds.width().max(1.0))
    };
    let at = |v: f32| ((v - start) / len).clamp(0.0, 1.0);
    let point = |v: f32| {
        if vertical {
            Vector2::new(bounds.left, v)
        } else {
            Vector2::new(v, bounds.top)
        }
    };
    let opaque = ColorF::new(0.0, 0.0, 0.0, 1.0);
    let gradient = session.create_linear_gradient(
        point(start),
        point(start + len),
        &[
            GradientStop::new(0.0, opaque),
            GradientStop::new(at(gap.0 - 1.0), opaque),
            GradientStop::new(at(gap.0), ColorF::TRANSPARENT),
            GradientStop::new(at(gap.1), ColorF::TRANSPARENT),
            GradientStop::new(at(gap.1 + 1.0), opaque),
            GradientStop::new(1.0, opaque),
        ],
    )?;
    let brush: b::ID2D1Brush = gradient.as_raw_brush().cast()?;
    let context: b::ID2D1DeviceContext = session.raw().cast()?;
    let params = b::D2D1_LAYER_PARAMETERS1 {
        contentBounds: b::D2D_RECT_F {
            left: bounds.left,
            top: bounds.top,
            right: bounds.left + bounds.width(),
            bottom: bounds.top + bounds.height(),
        },
        maskTransform: windows_numerics::Matrix3x2::identity(),
        opacity: 1.0,
        opacityBrush: ManuallyDrop::new(Some(brush.clone())),
        ..Default::default()
    };
    unsafe { context.PushLayer(&params, None::<&b::ID2D1Layer>) };
    drop(ManuallyDrop::into_inner(params.opacityBrush));
    Ok(brush)
}

/// Ends the layer `push_strip_fade` (or `push_cut_out`, `push_span_gap`) started.
fn pop_strip_fade(session: &DrawingSession<'_>, _brush: b::ID2D1Brush) {
    if let Ok(context) = session.raw().cast::<b::ID2D1DeviceContext>() {
        unsafe { context.PopLayer() };
    }
}

impl TitleDeco {
    /// Width of the up button zone (DIPs) — the app hit-tests the same rectangle.
    pub const UP_X: f32 = 6.0;
    pub const UP_W: f32 = 28.0;
    pub const ICON_W: f32 = 24.0;
    /// Roll-up chevron button: a 32 × 32 box at the right end of the title row.
    pub const CHEVRON_W: f32 = 32.0;
    pub const CHEVRON_RIGHT_MARGIN: f32 = 4.0;

    /// The up button box (DIPs) for a title row `title_h` tall.
    pub fn up_box(title_h: f32) -> Rect {
        Rect::from_xywh(Self::UP_X, (title_h - 28.0) / 2.0, Self::UP_W, 28.0)
    }

    /// The chevron box (DIPs) for a fence `width` wide with a title row `title_h` tall; the
    /// app hit-tests the same rectangle.
    pub fn chevron_box(width: f32, title_h: f32) -> Rect {
        Rect::from_xywh(
            width - Self::CHEVRON_W - Self::CHEVRON_RIGHT_MARGIN,
            (title_h - Self::CHEVRON_W) / 2.0,
            Self::CHEVRON_W,
            Self::CHEVRON_W,
        )
    }

    /// The collapse chevron of a left tab column `rail_w` wide in a window `height` tall,
    /// centred in the room under the tabs (`RAIL_BOTTOM`), never above the last tab's end
    /// `rows_end`: while the fence collapses or expands the moving bottom edge hides it instead
    /// of it sliding over the tab. With `rows_start` given, the room is above the tabs (rows
    /// at the end of a column that rests at the fence's bottom edge, GitHub #269): centred
    /// in it, never under the first tab's start, so the moving top edge hides it the same
    /// way. The app hit-tests the same box.
    pub fn rail_chevron_box(
        rail_w: f32,
        height: f32,
        rows_end: f32,
        rows_start: Option<f32>,
    ) -> Rect {
        let gap = (RAIL_BOTTOM - Self::CHEVRON_W) * 0.5;
        let top = match rows_start {
            Some(start) => gap.min(start - gap - Self::CHEVRON_W),
            None => (height - Self::CHEVRON_W - gap).max(rows_end + gap),
        };
        Rect::from_xywh(
            ((rail_w - Self::CHEVRON_W) * 0.5).max(0.0),
            top,
            Self::CHEVRON_W,
            Self::CHEVRON_W,
        )
    }

    /// The view button: a 28 × 28 box, as the up button's.
    pub const VIEW_W: f32 = 28.0;

    /// The view button's box (DIPs) in the title row of a fence `width` wide: right before the
    /// lock glyph's slot, or the chevron's box without one. The app hit-tests the same box.
    pub fn view_box(&self, width: f32, title_h: f32) -> Rect {
        Rect::from_xywh(
            Self::chevron_box(width, title_h).left - self.end_w(),
            (title_h - Self::VIEW_W) / 2.0,
            Self::VIEW_W,
            Self::VIEW_W,
        )
    }

    /// The view button in a left tab column: right after the column's chevron
    /// ([`TitleDeco::rail_chevron_box`]), in the chevron's room. None in a column too narrow
    /// for both.
    pub fn rail_view_box(
        rail_w: f32,
        height: f32,
        rows_end: f32,
        rows_start: Option<f32>,
    ) -> Option<Rect> {
        let chevron = Self::rail_chevron_box(rail_w, height, rows_end, rows_start);
        (chevron.right + Self::VIEW_W <= rail_w).then(|| {
            Rect::from_xywh(
                chevron.right,
                chevron.top + (chevron.height() - Self::VIEW_W) / 2.0,
                Self::VIEW_W,
                Self::VIEW_W,
            )
        })
    }

    /// Room kept free for the view button: none in a row without one.
    pub fn view_w(&self) -> f32 {
        if self.view { Self::VIEW_W } else { 0.0 }
    }

    /// Room kept free before the chevron's box for the view button and the lock glyph: the
    /// name, the tabs, a smart fence's capsule and a filter tag end before it. The count of a
    /// rolled fence, which shows no view button, stands in the button's place.
    pub fn end_w(&self) -> f32 {
        self.lock_w() + self.view_w()
    }

    /// Room the lock glyph takes before the chevron's box (DIPs): a 12 DIP glyph in a 16 DIP
    /// slot.
    pub const LOCK_W: f32 = 16.0;

    /// Room kept free before the chevron's box for the lock glyph: none unless locked.
    pub fn lock_w(&self) -> f32 {
        if self.locked { Self::LOCK_W } else { 0.0 }
    }

    /// The lock glyph's slot (DIPs) in the title row of a fence `width` wide: right before the
    /// chevron's box. The app's infotip uses the same box.
    pub fn lock_box(width: f32, title_h: f32) -> Rect {
        let chevron = Self::chevron_box(width, title_h);
        Rect::from_xywh(
            chevron.left - Self::LOCK_W,
            chevron.top,
            Self::LOCK_W,
            chevron.height(),
        )
    }

    /// The lock glyph's slot in a left tab column: right before the column's chevron
    /// ([`TitleDeco::rail_chevron_box`]), in the chevron's room.
    pub fn rail_lock_box(rail_w: f32, height: f32, rows_end: f32, rows_start: Option<f32>) -> Rect {
        let chevron = Self::rail_chevron_box(rail_w, height, rows_end, rows_start);
        Rect::from_xywh(
            (chevron.left - Self::LOCK_W).max(0.0),
            chevron.top,
            Self::LOCK_W,
            chevron.height(),
        )
    }

    /// The portal up button at the end of the shown tab's `row` in a left tab column; the app
    /// hit-tests the same box.
    pub fn rail_up_box(row: Rect) -> Rect {
        Rect::from_xywh(
            row.right - 26.0,
            row.top + (row.height() - 24.0) * 0.5,
            24.0,
            24.0,
        )
    }

    /// The up button sits at the far left (the folder glyph is hidden, so it cannot be it).
    pub fn up_at_left(&self) -> bool {
        self.up_button && !self.folder_icon
    }

    /// Where the title text starts (left-aligned).
    pub fn title_x(&self) -> f32 {
        let mut x = 16.0;
        if self.up_at_left() {
            x += Self::UP_W;
        }
        if self.folder_icon {
            x += Self::ICON_W;
        }
        if self.desktop_icon {
            x += Self::ICON_W;
        }
        x
    }

    /// Room the glyphs before a single title take (folder, then Task View).
    pub fn glyphs_w(&self) -> f32 {
        (u8::from(self.folder_icon) + u8::from(self.desktop_icon)) as f32 * Self::ICON_W
    }
}

/// Task View (Segoe Fluent E7C4): the glyph of a fence that shows on some virtual desktops only.
pub const DESKTOP_GLYPH: &str = "\u{E7C4}";

/// Least room kept free at the right end of the title row: the roll-up chevron.
pub const TITLE_RIGHT_RESERVE: f32 = 40.0;

/// A filter tag never reaches left of this (the title's left padding).
const TAG_LEFT_LIMIT: f32 = 16.0;

/// What of a filter tag fits its title row (`FenceChrome::filter_tag_fit`): its box, the text as
/// shown, and whether the count and the type chip are.
#[derive(Clone, Debug, PartialEq)]
pub struct TagFit {
    pub rect: Rect,
    pub text: String,
    pub count: bool,
    pub kind: bool,
}

impl TagFit {
    /// Everything of `tag` shows (no tooltip needed).
    pub fn whole(&self, (kind, text, count): (&str, &str, &str)) -> bool {
        self.text == text && (self.count || count.is_empty()) && (self.kind || kind.is_empty())
    }
}

/// Left edge of a title-row unit `unit_w` DIPs wide (the title with its folder glyph, or the
/// whole tab strip) that may occupy `start..end` of a row `width` DIPs wide. Centred means
/// centred on the whole fence, pushed aside only when it would reach into `start` / `end`.
pub fn aligned_x(
    align: pecofence_core::TitleAlign,
    width: f32,
    start: f32,
    end: f32,
    unit_w: f32,
) -> f32 {
    let last = (end - unit_w.max(0.0)).max(start);
    match align {
        pecofence_core::TitleAlign::Left => start,
        pecofence_core::TitleAlign::Center => ((width - unit_w) * 0.5).clamp(start, last),
        pecofence_core::TitleAlign::Right => last,
    }
}

/// One tab header in the title row (DIPs, x/w along the title).
pub struct TabDraw<'a> {
    pub key: u128,
    pub x: f32,
    pub w: f32,
    pub title: &'a str,
    pub title_size: u8,
    pub title_color: Option<ColorF>,
    /// A folder portal tab: its folder glyph is drawn before the caption (`TAB_ICON_W` wider).
    pub folder_icon: bool,
    /// The shown tab of a folder portal inside a subfolder: its folder glyph is drawn as the up
    /// button (`FenceChrome::tab_up_box`), with the up button's hover and pressed looks.
    pub up_button: bool,
    /// The window shows on some virtual desktops only: the Task View glyph follows the folder
    /// glyph's slot (`TAB_ICON_W` wider again).
    pub desktop_icon: bool,
    pub active: bool,
    /// PointerOver pill alpha 0..=1.
    pub hover: f32,
    /// Button held on this tab (TabViewItem pressed: layer fill, tertiary caption).
    pub pressed: bool,
    /// The tab's colour (its own, else its fence tint), drawn as a thin bar under the caption.
    pub color: Option<ColorF>,
    /// Files are being dragged over this tab: drawn like a folder drop target (selection
    /// fill + accent ring), alpha 0..=1.
    pub drop_target: f32,
    /// This tab is being dragged along the strip: it rides under the pointer (`x` is the
    /// pointer-driven position, not its slot) and paints above its neighbours.
    pub dragging: bool,
    /// Whole-pill opacity 0..=1 (a tab that just joined the strip fades in).
    pub alpha: f32,
    /// Peek search: how many matches this tab holds, drawn as an accent badge after the
    /// caption (see [`FenceChrome::tab_badge_width`]).
    pub badge: Option<&'a str>,
}

/// Least width of the "N 项" caption a rolled fence shows before its chevron (DIPs); a longer
/// caption takes what it needs, see [`FenceChrome::rolled_count_room`].
pub const ROLLED_COUNT_W: f32 = 64.0;

/// Tab match badge (WinUI InfoBadge): 16 DIPs high, 5 DIPs of padding beside the number, 6 DIPs
/// after the caption.
/// 筛选's tag (DIPs): height and the × at its right end.
pub const TAG_H: f32 = 22.0;
pub const TAG_CLEAR_W: f32 = 22.0;
/// 智能栅栏's count capsule (DIPs): height and text padding.
const COUNT_CAPSULE_H: f32 = 18.0;
const COUNT_CAPSULE_PAD: f32 = 7.0;
const TAB_BADGE_H: f32 = 16.0;
const TAB_BADGE_PAD: f32 = 5.0;
const TAB_BADGE_GAP: f32 = 6.0;

/// Nested controls share the fence's radius, inset from its outer edge and limited by
/// their own height. This also applies to hover, pressed, drop and merge feedback.
pub fn header_control_radius(theme: &Theme, rect: Rect) -> f32 {
    if theme.liquid_glass {
        (theme.corner_radius - 4.0)
            .max(0.0)
            .min(rect.width().min(rect.height()) * 0.5)
    } else {
        4.0
    }
}

/// Room a folder glyph takes before a tab caption (DIPs).
const TAB_ICON_W: f32 = 20.0;

/// Width the folder glyph adds before a tab caption: `TAB_ICON_W` for a folder tab, else 0.
pub fn tab_icon_w(folder_icon: bool) -> f32 {
    if folder_icon { TAB_ICON_W } else { 0.0 }
}

/// Width the glyphs before a tab caption take: the folder glyph, then the Task View glyph.
pub fn tab_glyphs_w(folder_icon: bool, desktop_icon: bool) -> f32 {
    tab_icon_w(folder_icon) + tab_icon_w(desktop_icon)
}

/// A tab pill's caption as `FenceChrome::draw` lays it out: where it starts, how wide it is
/// drawn, its fitted text and the badge's width after it.
struct TabCaption {
    x: f32,
    w: f32,
    fitted: String,
    badge_w: f32,
}

/// The up button that takes a folder glyph's place, the glyph centred at `centre`: a 20 DIP
/// square around it, filled on hover and press.
fn glyph_up_square(centre: f32, title_h: f32) -> Rect {
    Rect::from_xywh(centre - 10.0, (title_h - 20.0) * 0.5, 20.0, 20.0)
}

/// Where a tab pill's folder glyph is centred when its caption starts at `caption_x`.
fn tab_glyph_centre(caption_x: f32) -> f32 {
    caption_x - 2.0 - TAB_ICON_W * 0.5
}

/// Where captions start in a left tab column row: after the colour dot when any tab has a
/// colour, and after the folder and Task View glyphs when any tab has them, so the names stay
/// aligned. Counted from the row's left edge; the name box of a row opens there.
pub fn rail_text_left(colored: bool, folders: bool, desktops: bool) -> f32 {
    (if colored { 24.0 } else { 10.0 }) + tab_glyphs_w(folders, desktops)
}

pub fn tab_text_padding(theme: &Theme) -> f32 {
    if theme.liquid_glass { 24.0 } else { 16.0 }
}

/// Least caption inset once a crowded strip squeezes the pills.
const TAB_TEXT_MIN_PADDING: f32 = 8.0;

/// Caption inset inside a pill `w` DIPs wide for a caption `text_w` wide: the theme's
/// padding while it fits, then shrinking to `TAB_TEXT_MIN_PADDING` before the caption is
/// elided, so a narrow fence keeps short tab names readable.
pub fn tab_text_inset(theme: &Theme, w: f32, text_w: f32) -> f32 {
    (w - text_w).clamp(TAB_TEXT_MIN_PADDING, tab_text_padding(theme))
}

/// Counts are secondary: a short collapsed fence must retain space for its title/tabs. A tab
/// strip that does not fit scrolls, so room for two of its narrowest tabs is enough.
/// `count_w` is the room the count's text takes ([`FenceChrome::rolled_count_room`]).
pub fn header_count_width(width: f32, tabs: usize, title_x: f32, count_w: f32) -> f32 {
    let (left, captions) = if tabs > 1 {
        let shown = tabs.min(2) as f32;
        (8.0, shown * 48.0 + (shown - 1.0) * 4.0)
    } else {
        (title_x, 64.0)
    };
    if width - left - 44.0 - captions >= count_w {
        count_w
    } else {
        0.0
    }
}

/// The portal up button's hover / pressed fill behind its glyph: transparent at rest,
/// SubtleFill fading in on hover, SubtleFillColorTertiary while pressed (a glass lens on liquid
/// glass).
fn draw_up_box_fill(
    session: &DrawingSession<'_>,
    backdrop: &Backdrop<'_>,
    theme: &Theme,
    scale: f32,
    box_r: Rect,
    state: TitleState,
    alpha: f32,
) -> Result<()> {
    let (hover, pressed) = (state.up_hover, state.up_pressed);
    draw_button_fill(
        session, backdrop, theme, scale, 3, box_r, hover, pressed, alpha,
    )
}

/// The hover / pressed fill of a small title-row button (the up button, the view button);
/// `key` names its glass lens among the row's.
#[allow(clippy::too_many_arguments)]
fn draw_button_fill(
    session: &DrawingSession<'_>,
    backdrop: &Backdrop<'_>,
    theme: &Theme,
    scale: f32,
    key: u128,
    box_r: Rect,
    hover: f32,
    pressed: bool,
    alpha: f32,
) -> Result<()> {
    if theme.liquid_glass && (pressed || hover > 0.0) {
        draw_header_glass(
            session,
            backdrop,
            theme,
            scale,
            key,
            box_r,
            if pressed { 0.85 } else { 0.45 },
            alpha * if pressed { 1.0 } else { hover },
        )?;
    } else if pressed {
        let pill = session.create_solid_brush(with_alpha(theme.subtle_pressed, alpha))?;
        session.fill_rounded_rect(&RoundedRect::uniform(box_r, 4.0), &pill);
    } else if hover > 0.0 {
        let pill = session.create_solid_brush(with_alpha(theme.subtle_hover, hover * alpha))?;
        session.fill_rounded_rect(&RoundedRect::uniform(box_r, 4.0), &pill);
    }
    Ok(())
}

fn draw_header_glass(
    session: &DrawingSession<'_>,
    backdrop: &Backdrop<'_>,
    theme: &Theme,
    scale: f32,
    key: u128,
    rect: Rect,
    amount: f32,
    alpha: f32,
) -> Result<()> {
    if alpha <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Ok(());
    }
    let radius = header_control_radius(theme, rect);
    if let Backdrop::GpuGlass { material, .. } = backdrop {
        let mut material = material.borrow_mut();
        material.set_lens(theme.lens);
        material.draw_control(session, key, rect, scale, radius, amount * alpha)?;
    }
    let white = ColorF::new(1.0, 1.0, 1.0, 1.0);
    // A thin optical wash, not the opaque LayerOnAcrylic fill used by Fluent tabs.
    let wash = session.create_solid_brush(with_alpha(white, (0.018 + 0.075 * amount) * alpha))?;
    session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &wash);
    let rim = session.create_linear_gradient(
        Vector2::new(rect.left, rect.top),
        Vector2::new(rect.right, rect.bottom),
        &[
            GradientStop::new(0.0, with_alpha(white, (0.18 + 0.43 * amount) * alpha)),
            GradientStop::new(0.4, with_alpha(white, (0.04 + 0.08 * amount) * alpha)),
            GradientStop::new(
                0.65,
                ColorF::new(0.06, 0.12, 0.16, (0.02 + 0.06 * amount) * alpha),
            ),
            GradientStop::new(1.0, with_alpha(white, (0.08 + 0.21 * amount) * alpha)),
        ],
    )?;
    let px = Px::new(scale);
    session.draw_rounded_rect(&px.ring(rect, radius), &rim, px.hair());
    Ok(())
}

/// How much of the wallpaper the lens of the shown tab lets through (`draw_header_glass`).
const LENS_SELECTED: f32 = 0.78;

/// The opacity the caption of the shown tab is picked for. On Liquid Glass its lens shows the
/// wallpaper through the veil of 「更厚实」, so under it that much of the veil is gone: over a
/// light wallpaper in dark mode the pill is light while the plate around it is dark, and a
/// caption picked for the plate was white on it.
fn lens_opacity(theme: &Theme, opacity: f32, shown: bool) -> f32 {
    if theme.liquid_glass && shown && opacity > 1.0 {
        1.0 + (opacity - 1.0) * (1.0 - LENS_SELECTED)
    } else {
        opacity
    }
}

fn header_foreground(
    backdrop: &Backdrop<'_>,
    theme: &Theme,
    key: u128,
    area: Rect,
    scale: f32,
    opacity: f32,
    tint: Option<ColorF>,
) -> Theme {
    if let Backdrop::GpuGlass {
        material,
        wallpaper,
        rect,
        live,
        ..
    } = backdrop
    {
        // One text colour for the whole fence. Under a thick veil (「更厚实」) the shown tab's
        // lens is lighter or darker than the plate (`lens_opacity`): there each picks its own.
        let mut material = material.borrow_mut();
        material.keep_lens(key);
        if opacity > 1.0 {
            let area = [
                rect[0] + (area.left * scale).round() as i32,
                rect[1] + (area.top * scale).round() as i32,
                (area.width() * scale).round().max(1.0) as i32,
                (area.height() * scale).round().max(1.0) as i32,
            ];
            return material
                .control_foreground(key, *theme, wallpaper, area, opacity, tint, live.as_ref())
                .with_label_color(theme.label_color);
        }
    }
    *theme
}

/// The fence plate inside `outer` (the whole surface, or the part below a folded title row):
/// backdrop material, opacity veil, tint wash, sheen and the 1 px rim, all at `plate_a`
/// (a fully transparent fence fades them in only while the pointer is over it). `opacity` is
/// the per-fence multiplier, already clamped.
#[allow(clippy::too_many_arguments)]
fn draw_plate(
    session: &DrawingSession<'_>,
    bitmaps: &mut BitmapCache,
    theme: &Theme,
    scale: f32,
    width: f32,
    height: f32,
    outer: Rect,
    rest_top: f32,
    radius: f32,
    backdrop: &Backdrop<'_>,
    opacity: f32,
    plate_a: f32,
    pill_a: f32,
    hover: f32,
    style: FenceStyle,
    square_top: bool,
) -> Result<()> {
    let px = Px::new(scale);
    let plate_top = outer.top;
    // The rounded shape of the fills and the rim. With square top corners it starts one radius
    // above the plate, where the surface cuts it off: the sides run straight up to the edge.
    let shape = if square_top {
        Rect::from_xywh(
            outer.left,
            outer.top - radius,
            outer.width(),
            outer.height() + radius,
        )
    } else {
        outer
    };
    let shape = style.strip.map_or(shape, |s| s.squared(shape, radius));
    // The crop is anchored at the window's top left and may cover more than the surface (size
    // animation): the surface clips it, and the compositor clip cuts it at a folded top.
    let crop_rect = |crop: &BackdropCrop<'_>| {
        Rect::from_xywh(0.0, 0.0, crop.width.max(width), crop.height.max(height))
    };
    match *backdrop {
        Backdrop::GpuGlass {
            material,
            wallpaper,
            rect,
            scale,
            live,
        } => {
            // A folded title row moves the lens (and its bezel) down to the plate top, or ends
            // it above a row folded away at the bottom. While the row glides, the lens is
            // built for the height it ends at and stretched.
            let inset = (plate_top * scale).round() as i32;
            let folded = ((height - outer.height()) * scale).round() as i32;
            // (The lens of a strip reaches beyond the edge of the screen too: no rim there.)
            let out = ((shape.left - outer.left) * scale).round() as i32;
            let wide = rect[2] + ((shape.width() - outer.width()) * scale).round() as i32;
            let lens = [
                rect[0] + out,
                rect[1] + inset,
                wide,
                (rect[3] - folded).max(1),
            ];
            let rest_h = (rect[3] - (rest_top * scale).round() as i32).max(1);
            // (On a clearer plate the picture is drawn whole, see `glass_material_alpha`: sharper,
            // so that it still looks clearer than the default plate.)
            let live = live.map(|l| crate::LiveGlass {
                frost_sigma: l.frost_sigma
                    * if opacity < 1.0 {
                        crate::gpu_glass::LIVE_FROST_CLEAR
                    } else {
                        1.0
                    },
                ..l
            });
            material.borrow_mut().set_lens(theme.lens);
            let result = material.borrow_mut().draw(
                session,
                &mut bitmaps.glass_wallpaper,
                wallpaper,
                lens,
                rest_h,
                Vector2::new(out as f32, inset as f32),
                scale,
                radius,
                glass_material_alpha(opacity, plate_a, live.is_some()),
                hover,
                live.as_ref(),
            );
            if let Err(error) = result {
                if windows_canvas::is_device_lost(error.code()) {
                    return Err(error);
                }
                let fallback = if theme.text_primary.r > 0.5 {
                    Theme::dark().solid_fill
                } else {
                    Theme::light().solid_fill
                };
                let fill = session.create_solid_brush(with_alpha(fallback, plate_a))?;
                session.fill_rounded_rect(&RoundedRect::uniform(shape, radius), &fill);
            } else {
                let mut c = theme.glass_layer_fill;
                c.a *= opacity.min(1.0) * plate_a;
                let layer = session.create_solid_brush(c)?;
                session.fill_rect(&outer, &layer);
            }
        }
        Backdrop::MicaLike(crop) if crop.image.width > 0 && crop.image.height > 0 => {
            let bitmap = bitmaps.get_or_upload(session, crop.key, crop.image)?;
            session.draw_bitmap(&bitmap, &crop_rect(&crop), glass_alpha(opacity) * plate_a);
            let mut c = theme.layer_fill;
            c.a *= opacity.min(1.0) * plate_a;
            let layer = session.create_solid_brush(c)?;
            session.fill_rect(&outer, &layer);
        }
        Backdrop::Glass(crop, scale) if crop.image.width > 0 && crop.image.height > 0 => {
            let bitmap = if theme.liquid_glass {
                match bitmaps.get(crop.key) {
                    Some(bitmap) => bitmap,
                    None => {
                        let overlay = crate::liquid_glass::refracted_overlay(
                            crop.image,
                            width,
                            crop.height.max(height),
                            radius,
                        );
                        bitmaps.get_or_upload(session, crop.key, &overlay)?
                    }
                }
            } else {
                bitmaps.get_or_upload(session, crop.key, crop.image)?
            };
            // A docked fence opens over the desktop icons at the edge of the screen: they do not
            // show through it, only the wallpaper does.
            let alpha = if theme.liquid_glass {
                opacity.min(1.0)
            } else if style.dock.is_some() {
                1.0
            } else {
                glass_alpha(opacity)
            };
            session.draw_bitmap(&bitmap, &crop_rect(&crop), alpha * plate_a);
            let mut c = theme.glass_layer_fill;
            c.a *= opacity.min(1.0) * plate_a;
            let layer = session.create_solid_brush(c)?;
            session.fill_rect(&outer, &layer);
            // Acrylic grain: tile the noise texture at exactly one texel per device pixel.
            if !theme.liquid_glass {
                let tile = crate::backdrop::noise_tile();
                let noise = bitmaps.get_or_upload(session, NOISE_BITMAP_KEY, tile)?;
                let step = crate::backdrop::NOISE_TILE_PX as f32 / scale.max(0.5);
                let mut y = 0.0;
                while y < height {
                    let mut x = 0.0;
                    while x < width {
                        session.draw_bitmap(&noise, &Rect::from_xywh(x, y, step, step), plate_a);
                        x += step;
                    }
                    y += step;
                }
            }
        }
        Backdrop::SystemMaterial => {
            let layer = session.create_solid_brush(with_alpha(theme.layer_fill, plate_a))?;
            session.fill_rounded_rect(&RoundedRect::uniform(shape, radius), &layer);
        }
        _ => {
            let fill = session.create_solid_brush(with_alpha(theme.solid_fill, plate_a))?;
            session.fill_rounded_rect(&RoundedRect::uniform(shape, radius), &fill);
        }
    }

    if opacity > 1.0 {
        let veil = session.create_solid_brush(with_alpha(theme.opacity_veil(opacity), plate_a))?;
        session.fill_rounded_rect(&RoundedRect::uniform(shape, radius), &veil);
    }
    if let Some(mut tint) = style.tint {
        // Per-fence colour: a translucent wash so the glass still reads as glass. Stronger on
        // a strip, which has little room to show it.
        tint.a = if style.strip.is_some() { 0.4 } else { 0.22 } * plate_a;
        if style.tint_title_only && style.tab_rail > 0.0 {
            // A left tab column is the title bar: the plate's rounded left corners, a straight
            // right edge where the icons start.
            let edge = (style.tab_rail / outer.width().max(1.0)).min(1.0);
            let soft = (px.hair() / outer.width().max(1.0)).min(1.0 - edge);
            let wash = session.create_linear_gradient(
                Vector2::new(outer.left, 0.0),
                Vector2::new(outer.right, 0.0),
                &[
                    GradientStop::new(0.0, tint),
                    GradientStop::new(edge, tint),
                    GradientStop::new(edge + soft, ColorF::TRANSPARENT),
                ],
            )?;
            session.fill_rounded_rect(&RoundedRect::uniform(shape, radius), &wash);
        } else if style.tint_title_only {
            // Only the title row (what of it the fold leaves): the plate's rounded top
            // corners, a straight bottom edge where the icons start. A row at the bottom: the
            // wash runs up from the plate's bottom edge.
            let band = theme.title_height.min(height) - (height - outer.height());
            if band > 0.0 {
                let edge = band / outer.height().max(1.0);
                let soft = (px.hair() / outer.height().max(1.0)).min(1.0 - edge.min(1.0));
                let (from, to) = if style.title_below {
                    (outer.bottom, outer.top)
                } else {
                    (plate_top, outer.bottom)
                };
                let wash = session.create_linear_gradient(
                    Vector2::new(0.0, from),
                    Vector2::new(0.0, to),
                    &[
                        GradientStop::new(0.0, tint),
                        GradientStop::new(edge.min(1.0), tint),
                        GradientStop::new((edge + soft).min(1.0), ColorF::TRANSPARENT),
                    ],
                )?;
                session.fill_rounded_rect(&RoundedRect::uniform(shape, radius), &wash);
            }
        } else {
            let wash = session.create_solid_brush(tint)?;
            session.fill_rounded_rect(&RoundedRect::uniform(shape, radius), &wash);
        }
    }

    // A script or plugin fence's backing (`Theme::backing`): one tint over the whole plate
    // inside its rim, the title row included, so that no edge shows under the title.
    if theme.backing.a > 0.0 {
        let mut c = theme.backing;
        c.a *= plate_a;
        let backing = session.create_solid_brush(c)?;
        let inside = Rect::from_xywh(
            shape.left + px.hair(),
            shape.top + px.hair(),
            (shape.width() - 2.0 * px.hair()).max(0.0),
            (shape.height() - 2.0 * px.hair()).max(0.0),
        );
        let corner = (radius - px.hair()).max(0.0);
        session.fill_rounded_rect(&RoundedRect::uniform(inside, corner), &backing);
    }

    // A quiet, directional reflection gives sampled materials depth without adding a
    // header band. It is static at rest; existing title hover tweens gently lift the edge.
    let sampled_material = matches!(
        backdrop,
        Backdrop::Glass(..) | Backdrop::MicaLike(..) | Backdrop::GpuGlass { .. }
    );
    if sampled_material && !theme.liquid_glass {
        let sheen = bitmaps.linear_gradient(
            session,
            (0.0, plate_top),
            (width, height.max(plate_top + 1.0)),
            &[
                GradientStop::new(0.0, with_alpha(theme.glass_rim_top, 0.16 * plate_a)),
                GradientStop::new(0.48, ColorF::TRANSPARENT),
                GradientStop::new(1.0, with_alpha(theme.glass_rim_bottom, 0.12 * plate_a)),
            ],
        )?;
        session.fill_rounded_rect(&RoundedRect::uniform(shape, radius), &*sheen);
    }

    // A single 1 px rim, lit from the upper left and snapped to device pixels at every DPI.
    let rim_rect = px.ring(shape, radius);
    if sampled_material && theme.liquid_glass {
        // The GPU material lights its own rim (kube's specular ring).
        if !matches!(backdrop, Backdrop::GpuGlass { .. }) {
            let saved = session.transform();
            session.set_transform(&(Matrix3x2::translation(0.0, plate_top) * saved));
            let drawn = crate::liquid_glass::draw_reflection(
                session,
                theme,
                scale,
                width,
                outer.height(),
                pill_a,
                opacity,
            );
            session.set_transform(&saved);
            drawn?;
        }
    } else if sampled_material {
        let rim = bitmaps.linear_gradient(
            session,
            (0.0, plate_top),
            (width * 0.65, height.max(plate_top + 1.0)),
            &[
                GradientStop::new(
                    0.0,
                    with_alpha(theme.glass_rim_top, (1.0 + 0.2 * pill_a) * plate_a),
                ),
                GradientStop::new(
                    0.55,
                    with_alpha(
                        lerp(theme.glass_rim_top, theme.glass_rim_bottom, 0.72),
                        plate_a,
                    ),
                ),
                GradientStop::new(1.0, with_alpha(theme.glass_rim_bottom, plate_a)),
            ],
        )?;
        session.draw_rounded_rect(&rim_rect, &*rim, px.hair());
    } else {
        let stroke = session.create_solid_brush(with_alpha(theme.stroke, plate_a))?;
        session.draw_rounded_rect(&rim_rect, &stroke, px.hair());
    }
    Ok(())
}

impl StripLook {
    /// `r` with its square corners `by` beyond the screen's edge, where the surface cuts them.
    fn squared(&self, r: Rect, by: f32) -> Rect {
        let left = if self.right { 0.0 } else { by };
        Rect::from_xywh(r.left - left, r.top, r.width() + by, r.height())
    }
}

/// What a text in `ink` at `alpha` is drawn over: light text the shadow Windows gives the names
/// of its desktop icons, dark text nothing (nor a light title of its own on a light plate). A
/// theme file's own halo and shadow take that place: the halo in its colour, else dark under
/// light text and light under dark text (`soft`: fainter, in list and details rows).
fn text_edge(theme: &Theme, ink: ColorF, alpha: f32, soft: bool) -> NameEdge {
    let light = ink.r > 0.5;
    let fx = theme.text_fx(ink);
    if fx == TextFx::NONE {
        return NameEdge {
            halo: None,
            shadow: (light && theme.text_primary.r > 0.5).then(|| TextShadow::windows(alpha)),
        };
    }
    let halo = fx.halo.unwrap_or(match (light, soft) {
        (true, false) => ColorF::new(0.0, 0.0, 0.0, 0.38),
        (true, true) => ColorF::new(0.0, 0.0, 0.0, 0.28),
        (false, false) => ColorF::new(1.0, 1.0, 1.0, 0.55),
        (false, true) => ColorF::new(1.0, 1.0, 1.0, 0.28),
    });
    let width = fx.halo_width.unwrap_or(TextFx::HALO_WIDTH);
    NameEdge {
        halo: (width > 0.0).then(|| (with_alpha(halo, alpha), width)),
        shadow: fx.shadow.map(|c| TextShadow {
            color: with_alpha(c, alpha),
            soft: Some((
                fx.shadow_blur.unwrap_or(TextFx::SHADOW_BLUR),
                fx.shadow_offset.unwrap_or(TextFx::SHADOW_OFFSET),
            )),
            passing: false,
            moving: false,
        }),
    }
}

/// [`text_edge`] of the texts of a note, a script or a clock, and how far below the text a
/// theme file's halo goes (`draw_edge`). None on a backing, which makes the text read.
#[derive(Clone, Copy)]
struct ToolEdge(NameEdge, Option<f32>);

impl ToolEdge {
    fn of(theme: &Theme, below: Option<f32>) -> Option<Self> {
        let mut edge = text_edge(theme, theme.text_primary, 1.0, below.is_some());
        if let Some(shadow) = &mut edge.shadow {
            shadow.passing = true;
        }
        (theme.backing.a <= 0.0).then_some(Self(edge, below))
    }
}

/// The hairline of a "按时间分组" section header: from 8 DIPs after the caption's end
/// (`text_end`) to `right`, one device pixel, vertically centred on the band.
fn draw_group_rule(
    session: &DrawingSession<'_>,
    px: Px,
    header: &GroupHeaderDraw<'_>,
    text_end: f32,
    right: f32,
    line: &Brush,
) {
    let x0 = px.snap(text_end + 8.0);
    let x1 = px.snap(right);
    if x1 > x0 {
        let y = px.snap(header.y + header.h / 2.0);
        session.fill_rect(&Rect::from_xywh(x0, y, x1 - x0, px.hair()), line);
    }
}

/// Rotation of the ChevronUp glyph (degrees) for a roll progress 0 (expanded) ..= 1 (rolled):
/// half a turn, so the resting rolled state is ChevronDown.
pub fn chevron_angle(roll_t: f32) -> f32 {
    180.0 * roll_t.clamp(0.0, 1.0)
}

/// The roll progress the chevron shows: the roll's own, or the rolled end while the fence is
/// open only by a hover expansion (`peek` 1). There a click on the chevron keeps the fence
/// open, as its tip and the fence menu say (展开): with the glyph of an open fence the click
/// changed nothing on screen.
pub fn chevron_turn(roll_t: f32, peek: f32) -> f32 {
    roll_t.max(peek).clamp(0.0, 1.0)
}

/// How selected a row of a left tab column looks (0..=1): the shown tab while the fence is
/// `expanded` (1 - roll progress; a collapsed column shows its tabs alike), a dragged tab always.
pub fn rail_selected(active: bool, dragging: bool, expanded: f32) -> f32 {
    if dragging {
        1.0
    } else if active {
        expanded.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Opacity of a left tab column's chevron: the column's hover, faded out by the roll progress
/// (0 expanded ..= 1 collapsed to the column, which has no chevron).
pub fn rail_chevron_alpha(hover: f32, roll_t: f32) -> f32 {
    hover.clamp(0.0, 1.0) * (1.0 - roll_t.clamp(0.0, 1.0))
}

/// `BitmapCache` key of the acrylic noise tile (one upload per device).
/// How much of the fence plate is the (blurred, tinted) wallpaper crop and how much is the real
/// desktop behind the window showing through. 1.0 = the old fully opaque plate; the default lets
/// the desktop bleed through, which is what "transparency" means to a user. The per-fence
/// opacity setting (外观 → 更透明 / 更厚实) scales it.
pub const GLASS_OPACITY: f32 = 0.55;

pub(crate) fn glass_alpha(opacity: f32) -> f32 {
    (GLASS_OPACITY * opacity).clamp(0.1, 1.0)
}

/// Alpha the Liquid Glass plate is drawn at. A real-time capture on a 更透明 fence is the
/// desktop's own wallpaper one frame late: under the plate's alpha the real wallpaper shows
/// through as a second, refracted copy of the same picture, a few pixels apart, for as long as
/// the fence stands. That is one picture twice, so the capture is drawn at full strength, with
/// less blur (`LIVE_FROST_CLEAR`), and only the tint layer above it thins. A still capture keeps
/// the see-through look (it is not the desktop's picture any more, only a softer pane), and a
/// plate fading in keeps its fade.
fn glass_material_alpha(opacity: f32, plate_a: f32, live: bool) -> f32 {
    if live && opacity < 1.0 && plate_a >= 0.999 {
        1.0
    } else {
        opacity.min(1.0) * plate_a
    }
}

const NOISE_BITMAP_KEY: &str = "backdrop:noise";

/// Extra selection-fill alpha of a hovered selected item (LISS_HOTSELECTED / WinUI
/// SelectedPointerOver): dark accent 0x33 -> 0x40, light 0x29 -> 0x36.
const HOT_SELECTED_LIFT: f32 = 0x0D as f32 / 255.0;

#[derive(Clone, Copy)]
pub struct ContentDraw<'a> {
    pub items: &'a [ItemCell<'a>],
    /// Section headers between the row blocks of grouped items.
    pub group_headers: &'a [GroupHeaderDraw<'a>],
    pub icon_size: f32,
    pub label_lines: u8,
    pub line_h: f32,
    /// Cell top pad above the icon and gap between icon and label (GridMetrics).
    pub icon_top: f32,
    pub label_gap: f32,
    /// Overlay scrollbar thumb when the content overflows.
    pub scrollbar: Option<ScrollbarDraw>,
    /// The text of an empty fence and how strongly it shows (0..=1): whole in a fence at
    /// rest, and what the last icon fading out or the first one fading in leaves of it, so
    /// the two cross-fade.
    pub empty_text: Option<(&'a str, f32)>,
    /// The content height (DIPs) `empty_text` is placed by when that is not the present one:
    /// the height the fence had while it was empty. A fence of automatic height grows under
    /// arriving icons, and the text that fades out stays where it stood.
    pub empty_text_height: Option<f32>,
    /// A clickable row under `empty_text` (「启动 Everything」).
    pub empty_action: Option<EmptyAction<'a>>,
    /// Fence-wide drop wash + accent ring alpha 0..=1 (a drag hovers the fence itself).
    pub drop_highlight: f32,
    /// Rubber-band selection rectangle in content DIPs (already scrolled), while dragging.
    pub marquee: Option<Rect>,
    /// Insertion caret (accent bar) while an internal drag reorders the grid, and its alpha.
    pub insert_caret: Option<Rect>,
    pub insert_caret_alpha: f32,
    /// 0 = accent selection (active window), 1 = neutral grey (another window is active).
    pub selection_inactive: f32,
    /// The items end here (surface DIPs): 「调整大小时按整行整列对齐」 leaves the height under
    /// the whole rows empty. `f32::INFINITY` = the surface's bottom.
    pub items_bottom: f32,
    /// Hover and selection plates end here (surface DIPs): a fence that scrolls keeps
    /// `SCROLL_STRIP` clear for the thumb. `f32::INFINITY` = no limit.
    pub plates_right: f32,
    /// A small capsule with a short text at a place of its own (「桌面」's "+N": that many
    /// icons found no cell on the screen), drawn over the items.
    pub corner_mark: Option<CornerMark<'a>>,
    /// Icons are gliding to other places: every name is drawn as text. A kept picture is for
    /// one part of a pixel, and a name in motion stands at another one in every frame, so
    /// each frame made new pictures and none was used twice (`name_pictures`).
    pub names_as_text: bool,
    /// Icons are gliding: the shadows of the names go by whole pixels (`TextShadow::moving`).
    pub gliding: bool,
}

impl ContentDraw<'_> {
    /// Where the name of `cell` goes: as many lines as names have here, or `unfolded` ones.
    fn label_rect(&self, cell: &ItemCell<'_>, unfolded: u32) -> Rect {
        Rect::from_xywh(
            cell.x + cell.label_inset,
            cell.y + self.icon_top + self.icon_size + self.label_gap,
            (cell.w - cell.label_inset * 2.0).max(1.0),
            self.line_h * (unfolded as f32).max(f32::from(self.label_lines)),
        )
    }
}

/// See [`ContentDraw::corner_mark`]: its text, where it is (surface DIPs, as
/// [`FenceChrome::corner_mark_size`] sizes it) and whether the pointer is over it.
#[derive(Clone, Copy)]
pub struct CornerMark<'a> {
    pub text: &'a str,
    pub rect: Rect,
    pub hover: bool,
}

/// Height of a corner mark and the room at each side of its text (DIPs).
const CORNER_MARK_H: f32 = 20.0;
const CORNER_MARK_PAD: f32 = 8.0;

/// How far outside its rectangle a cell may leave ink (DIPs): the keyboard ring, and the soft
/// shadow of its name or a theme file's edge, which can be as wide as 3 + 4 + three times 8.
pub fn cell_ink_margin(theme: &Theme) -> f32 {
    let reach = |fx: &TextFx| {
        if *fx == TextFx::NONE {
            return TextShadow::windows(1.0).reach();
        }
        let shadow = fx.shadow.map_or(0.0, |_| {
            fx.shadow_offset.unwrap_or(TextFx::SHADOW_OFFSET)
                + 3.0 * fx.shadow_blur.unwrap_or(TextFx::SHADOW_BLUR)
        });
        fx.halo_width.unwrap_or(TextFx::HALO_WIDTH) + shadow
    };
    (4.0 + reach(&theme.text_fx[0]).max(reach(&theme.text_fx[1]))).max(8.0)
}

impl ItemCell<'_> {
    /// A number that differs when the cell would be drawn differently (the things every cell
    /// shares are in [`ContentDraw::shared_signature`]). The icon counts by its key and by
    /// which image it is.
    pub fn signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for v in [
            self.x,
            self.y,
            self.w,
            self.h,
            self.hover,
            self.selection,
            self.drop_target,
            self.alpha,
            self.icon_alpha,
            self.label_inset,
        ] {
            v.to_bits().hash(&mut h);
        }
        self.icon_key.hash(&mut h);
        // Which picture: where it is kept, its size and a few of its pixels. The address
        // alone can be that of a picture that was dropped (an icon loaded again at the same
        // place): the cell counted as unchanged and kept the old icon in a part draw.
        if let Some(i) = self.icon {
            (i as *const Image as usize, i.width, i.height).hash(&mut h);
            for byte in i.bgra.iter().step_by((i.bgra.len() / 16).max(1)).take(16) {
                byte.hash(&mut h);
            }
        }
        self.label.hash(&mut h);
        (self.pressed, self.focused, self.dimmed, self.failed).hash(&mut h);
        self.full_label.hash(&mut h);
        h.finish()
    }

    /// Where the cell may leave ink (left, top, right, bottom in DIPs): its rectangle with
    /// `margin` around it ([`cell_ink_margin`]), and the lines of an unfolded name under it.
    pub fn ink(&self, line_h: f32, margin: f32) -> [f32; 4] {
        let unfolded = self
            .full_label
            .map_or(0.0, |(_, lines)| lines as f32 * line_h);
        [
            self.x - margin,
            self.y - margin,
            self.x + self.w + margin,
            self.y + self.h + unfolded + margin,
        ]
    }
}

impl ContentDraw<'_> {
    /// A number that differs when anything but the cells themselves, the theme and the
    /// scrollbar would be drawn differently: the scale, the surface's size, the name font and
    /// what the content shows besides its items. The theme and the scrollbar are compared as
    /// they are (`Theme` and `ScrollbarDraw` are `PartialEq`): formatted into a string and
    /// hashed, the theme cost an allocation and some microseconds at every draw.
    pub fn shared_signature(&self, scale: f32, width: f32, height: f32, font: u64) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for v in [
            scale,
            width,
            height,
            self.icon_size,
            self.line_h,
            self.icon_top,
            self.label_gap,
            self.drop_highlight,
            self.insert_caret_alpha,
            self.selection_inactive,
            self.items_bottom,
            self.plates_right,
            self.empty_text_height.unwrap_or(-1.0),
        ] {
            v.to_bits().hash(&mut h);
        }
        (font, self.label_lines).hash(&mut h);
        for g in self.group_headers {
            (g.y.to_bits(), g.h.to_bits(), g.text).hash(&mut h);
        }
        self.empty_text.map(|(t, a)| (t, a.to_bits())).hash(&mut h);
        self.empty_action.map(|a| (a.label, a.hover)).hash(&mut h);
        for r in [
            self.marquee,
            self.insert_caret,
            self.corner_mark.map(|m| m.rect),
        ] {
            r.map(|r| [r.left, r.top, r.right, r.bottom].map(f32::to_bits))
                .hash(&mut h);
        }
        self.corner_mark.map(|m| (m.text, m.hover)).hash(&mut h);
        h.finish()
    }
}

/// The brushes an item-state pass needs, created once per content draw. The per-item alphas
/// only recolour them (`ID2D1SolidColorBrush::SetColor`, no allocation), so a selection fade
/// over hundreds of items costs no COM objects per frame.
struct StateBrushes {
    /// Recoloured per item: subtle (hover / pressed) fill, selection fill and stroke.
    hover: Brush,
    sel_fill: Brush,
    sel_stroke: Brush,
    /// Fixed colours.
    focus_outer: Brush,
    focus_inner: Brush,
    /// Scratch brushes recoloured per use (never two of the same at once): faded label text
    /// (primary / secondary), the icon loading tile, the drop wash + ring and the insert
    /// caret. Every colour that varies per frame or per item goes through these, so 30 items
    /// fading in cost no brush allocations per frame.
    scratch_a: Brush,
    scratch_b: Brush,
}

impl StateBrushes {
    fn new(session: &DrawingSession<'_>, theme: &Theme) -> Result<Self> {
        Ok(Self {
            hover: session.create_solid_brush(theme.subtle_hover)?,
            sel_fill: session.create_solid_brush(theme.selection_fill)?,
            sel_stroke: session.create_solid_brush(theme.selection_stroke)?,
            focus_outer: session.create_solid_brush(theme.focus_outer)?,
            focus_inner: session.create_solid_brush(theme.focus_inner)?,
            scratch_a: session.create_solid_brush(theme.text_primary)?,
            scratch_b: session.create_solid_brush(theme.text_secondary)?,
        })
    }

    /// `scratch_a` recoloured to `c`.
    fn a(&self, c: ColorF) -> &Brush {
        self.scratch_a.set_color(c);
        &self.scratch_a
    }

    /// `scratch_b` recoloured to `c`.
    fn b(&self, c: ColorF) -> &Brush {
        self.scratch_b.set_color(c);
        &self.scratch_b
    }
}

/// Paints one item's state layers (selection, hover, pressed, focus ring) under its content.
/// Precedence: a drop target is an accent selection (its alpha fades in over 83 ms and wins
/// over a fading selection); selection and hover blend by alpha so a fading selection still
/// shows the hover beneath it. WinUI ListViewItem states: pressed swaps the subtle layer from
/// SubtleFillColorSecondary to SubtleFillColorTertiary (Pressed *replaces* PointerOver, so the
/// surface recedes rather than darkens); a selected item shows only its selection while
/// pressed (SelectedPressed = Selected); a hovered selected item lifts its selection fill
/// (SelectedPointerOver / LISS_HOTSELECTED), riding the 83 ms hover fade.
#[allow(clippy::too_many_arguments)]
fn draw_item_state(
    session: &DrawingSession<'_>,
    theme: &Theme,
    brushes: &StateBrushes,
    px: Px,
    rect: Rect,
    hover: f32,
    selection: f32,
    inactive: f32,
    pressed: bool,
    focused: bool,
    drop_target: f32,
) {
    let drop = drop_target.clamp(0.0, 1.0);
    let sel = selection.max(drop);
    // One subtle layer: PointerOver = SubtleFillColorSecondary, Pressed = SubtleFillColorTertiary
    // (an instant colour swap of the same layer; its alpha keeps following the hover fade).
    // Kept under a partial selection so the two fades never pop.
    let subtle_a = hover.clamp(0.0, 1.0) * (1.0 - sel);
    if subtle_a > 0.0 {
        let subtle = if pressed {
            theme.subtle_pressed
        } else {
            theme.subtle_hover
        };
        brushes.hover.set_color(with_alpha(subtle, subtle_a));
        session.fill_rounded_rect(&RoundedRect::uniform(rect, 4.0), &brushes.hover);
    }
    if sel > 0.0 {
        // Accent while this fence is the active window; neutral grey otherwise (drop targets
        // stay accent — drag feedback is not selection).
        let t = inactive * (1.0 - drop);
        let fill = lerp(theme.selection_fill, theme.selection_fill_inactive, t);
        // Hot-selected: the fill strengthens under the pointer (drag hover is already 0).
        let hot = hover.clamp(0.0, 1.0) * selection.clamp(0.0, 1.0);
        let fill = ColorF {
            a: (fill.a + HOT_SELECTED_LIFT * hot).min(1.0),
            ..fill
        };
        let stroke = lerp(theme.selection_stroke, theme.selection_stroke_inactive, t);
        brushes.sel_fill.set_color(with_alpha(fill, sel));
        brushes.sel_stroke.set_color(with_alpha(stroke, sel));
        session.fill_rounded_rect(&RoundedRect::uniform(rect, 4.0), &brushes.sel_fill);
        session.draw_rounded_rect(&px.ring(rect, 4.0), &brushes.sel_stroke, px.hair());
    }
    if focused {
        draw_focus_visual(
            session,
            px,
            rect,
            &brushes.focus_outer,
            &brushes.focus_inner,
        );
    }
}

/// FocusVisual: 2 px outer stroke on the edge of `rect`, 1 px inner stroke just inside it. The
/// one keyboard focus mark of a fence: around an icon's cell or a row, and around the title row
/// when no icon can carry it (`FenceChrome::draw_title_focus`).
fn draw_focus_visual(
    session: &DrawingSession<'_>,
    px: Px,
    rect: Rect,
    outer: &Brush,
    inner: &Brush,
) {
    let o = Rect::from_xywh(
        rect.left + 1.0,
        rect.top + 1.0,
        (rect.right - rect.left - 2.0).max(0.0),
        (rect.bottom - rect.top - 2.0).max(0.0),
    );
    session.draw_rounded_rect(&RoundedRect::uniform(o, 3.0), outer, 2.0);
    let i = Rect::from_xywh(
        rect.left + 2.0,
        rect.top + 2.0,
        (rect.right - rect.left - 4.0).max(0.0),
        (rect.bottom - rect.top - 4.0).max(0.0),
    );
    session.draw_rounded_rect(&px.ring(i, 2.0), inner, px.hair());
}

/// Fence-wide drop feedback (a drag hovers the fence itself), faded by `alpha`: the accent
/// wash (plan §6.2 dropWash, accent @ 0x14) filled inside the 1 px rim with rounded bottom
/// corners concentric with the DWM window corner (the top edge abuts the title row, so it stays
/// straight — the rounded top corners are pushed above the surface), plus the 2 px opaque
/// accent ring (dropRing) one hairline inside the rim, again concentric with it. The rim
/// pixels themselves stay untinted.
fn draw_drop_wash(
    session: &DrawingSession<'_>,
    theme: &Theme,
    brushes: &StateBrushes,
    width: f32,
    height: f32,
    alpha: f32,
) {
    if alpha <= 0.0 {
        return;
    }
    let alpha = alpha.min(1.0);
    let r = (theme.corner_radius - 1.0).max(0.0);
    session.fill_rounded_rect(
        &RoundedRect::uniform(
            Rect::from_xywh(1.0, -r, (width - 2.0).max(0.0), (height - 1.0 + r).max(0.0)),
            r,
        ),
        brushes.a(with_alpha(theme.drop_highlight, alpha)),
    );
    // 2 px stroke centred 2 DIP inside the edge: it spans 1..3 DIP, so its outer edge touches
    // the rim's inner edge and its centreline radius is the window radius minus 2.
    session.draw_rounded_rect(
        &RoundedRect::uniform(
            Rect::from_xywh(2.0, 2.0, (width - 4.0).max(0.0), (height - 4.0).max(0.0)),
            (theme.corner_radius - 2.0).max(0.0),
        ),
        brushes.b(with_alpha(theme.accent, alpha)),
        2.0,
    );
}

/// Insertion caret (2 DIP accent bar) at `r`, faded by `alpha`; rows clip it to `min_top`.
fn draw_insert_caret(
    session: &DrawingSession<'_>,
    theme: &Theme,
    brushes: &StateBrushes,
    r: Rect,
    min_top: f32,
    alpha: f32,
) {
    if alpha <= 0.0 {
        return;
    }
    let r = Rect {
        left: r.left.round(),
        top: r.top.round().max(min_top),
        right: r.right.round(),
        bottom: r.bottom.round(),
    };
    if r.bottom > r.top {
        session.fill_rounded_rect(
            &RoundedRect::uniform(r, 1.0),
            brushes.a(with_alpha(theme.selection_stroke, alpha.min(1.0))),
        );
    }
}

/// The pictures of the three marks of a cloud file (GitHub #185), with their bitmap keys:
/// `px` pixels square, made from shapes once per kind and size, in the looks File Explorer
/// has for them. Only online: a white cloud with a blue outline. On this PC: a white disc with
/// a green ring and tick. Always kept: a green disc with a white tick.
fn cloud_mark_picture(mark: CloudMark, px: u32) -> Rc<(String, Image)> {
    thread_local! {
        static MADE: RefCell<std::collections::HashMap<(CloudMark, u32), Rc<(String, Image)>>> =
            Default::default();
    }
    MADE.with_borrow_mut(|made| {
        made.entry((mark, px))
            .or_insert_with(|| {
                Rc::new((format!("cloud:{mark:?}@{px}"), cloud_mark_image(mark, px)))
            })
            .clone()
    })
}

/// See [`cloud_mark_picture`]. Each pixel takes its share of the shapes from its distance to
/// their edges, so the picture is smooth at every size.
pub fn cloud_mark_image(mark: CloudMark, px: u32) -> Image {
    const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
    const GREEN: [f32; 3] = [0.06, 0.48, 0.06];
    const BLUE: [f32; 3] = [0.0, 0.40, 0.75];
    let s = px as f32;
    let line = (s / 10.0).max(1.0);
    let (fill, ink) = match mark {
        CloudMark::Online => (WHITE, BLUE),
        CloudMark::Here => (WHITE, GREEN),
        CloudMark::Kept => (GREEN, WHITE),
    };
    let cover = |distance: f32| (0.5 - distance).clamp(0.0, 1.0);
    let mut bgra = vec![0u8; (px * px * 4) as usize];
    for (i, out) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % px) as f32 + 0.5, (i as u32 / px) as f32 + 0.5);
        // Distances in pixels from this pixel to a point and to a stretch between two points,
        // which are given in parts of the picture.
        let to = |(cx, cy): (f32, f32)| (x - cx * s).hypot(y - cy * s);
        let stretch = |a: (f32, f32), b: (f32, f32)| {
            let (dx, dy) = ((b.0 - a.0) * s, (b.1 - a.1) * s);
            let t =
                (((x - a.0 * s) * dx + (y - a.1 * s) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            to((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
        };
        // How far outside the mark's body the pixel is, and how far from its tick.
        let (body, tick) = match mark {
            CloudMark::Online => (
                (to((0.30, 0.60)) - 0.24 * s)
                    .min(to((0.54, 0.44)) - 0.30 * s)
                    .min(to((0.76, 0.62)) - 0.20 * s)
                    .min(stretch((0.30, 0.70), (0.76, 0.70)) - 0.14 * s),
                f32::MAX,
            ),
            _ => (
                to((0.5, 0.5)) - (s / 2.0 - 0.5),
                stretch((0.27, 0.52), (0.43, 0.67)).min(stretch((0.43, 0.67), (0.73, 0.35))),
            ),
        };
        // The ring runs just inside the edge; the filled disc has none.
        let ring = match mark {
            CloudMark::Kept => 0.0,
            _ => cover((body + line / 2.0).abs() - line / 2.0),
        };
        let inked = ring.max(cover(tick - line * 0.6));
        let alpha = cover(body);
        for (c, value) in out[..3].iter_mut().enumerate() {
            let colour = fill[2 - c] * (1.0 - inked) + ink[2 - c] * inked;
            *value = (colour * alpha * 255.0).round() as u8;
        }
        out[3] = (alpha * 255.0).round() as u8;
    }
    Image {
        width: px,
        height: px,
        bgra,
    }
}

/// Destination rectangle in device pixels for an icon bitmap of `img_w` x `img_h` fitted
/// inside the DIP square `(x, y, size, size)` at scale `scale`. Returns `(rect_px, exact)`
/// where `exact` is true when the fitted size matches the bitmap's pixel size (within half a
/// device pixel) so it can be copied 1:1 with nearest-neighbor sampling and no blur.
fn icon_dest_px(
    img_w: u32,
    img_h: u32,
    x: f32,
    y: f32,
    size: f32,
    scale: f32,
) -> (b::D2D_RECT_F, bool) {
    let (iw, ih) = (img_w as f32, img_h as f32);
    let k = (size / iw).min(size / ih);
    let (dw_px, dh_px) = (iw * k * scale, ih * k * scale);
    let exact = (dw_px - iw).abs() <= 0.5 && (dh_px - ih).abs() <= 0.5;
    let (w_px, h_px) = if exact {
        (iw, ih)
    } else {
        (dw_px.round().max(1.0), dh_px.round().max(1.0))
    };
    let left = ((x + (size - w_px / scale) / 2.0) * scale).round();
    let top = ((y + (size - h_px / scale) / 2.0) * scale).round();
    (
        b::D2D_RECT_F {
            left,
            top,
            right: left + w_px,
            bottom: top + h_px,
        },
        exact,
    )
}

/// Draws an icon bitmap fitted inside `(x, y, size, size)` (DIPs). Under the standard pure
/// translation + uniform `px.scale` transform, snaps the destination to whole device pixels;
/// when the bitmap matches 1:1, copies with nearest-neighbor sampling and aliased quad edges
/// so icons stay as sharp as Explorer's desktop icons (no half-pixel bilinear blur).
#[allow(clippy::too_many_arguments)]
fn draw_bitmap_crisp(
    session: &DrawingSession<'_>,
    bmp: &b::ID2D1Bitmap1,
    img: &Image,
    x: f32,
    y: f32,
    size: f32,
    opacity: f32,
    px: Px,
) -> Result<()> {
    let context: b::ID2D1DeviceContext = session.raw().cast()?;
    let mut placed = Matrix3x2::identity();
    // SAFETY: `context` is the active Direct2D draw pass for this session.
    unsafe { context.GetTransform(&mut placed) };
    let plain = placed.m12 == 0.0
        && placed.m21 == 0.0
        && (placed.m11 - px.scale).abs() < 0.001
        && (placed.m22 - px.scale).abs() < 0.001;
    if plain {
        let (dest_px, exact) = icon_dest_px(img.width, img.height, x, y, size, px.scale);
        let tx = Matrix3x2::translation(placed.m31.round(), placed.m32.round());
        // SAFETY: `context` is active, `bmp` belongs to its device, and transform (and
        // antialias mode for 1:1 copies) are restored before returning. Whole pixels onto
        // whole pixels avoid bilinear smoothing from subpixel positions or fractional DPI.
        unsafe {
            context.SetTransform(&tx);
            if exact {
                let mode = context.GetAntialiasMode();
                context.SetAntialiasMode(b::D2D1_ANTIALIAS_MODE_ALIASED);
                context.DrawBitmap(
                    bmp,
                    Some(&dest_px),
                    opacity,
                    b::D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    None,
                    None,
                );
                context.SetAntialiasMode(mode);
            } else {
                context.DrawBitmap(
                    bmp,
                    Some(&dest_px),
                    opacity,
                    b::D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
            }
            context.SetTransform(&placed);
        }
        return Ok(());
    }
    let (iw, ih) = (img.width as f32, img.height as f32);
    let k = (size / iw).min(size / ih);
    let (dw, dh) = (iw * k, ih * k);
    let dest = b::D2D_RECT_F {
        left: x + (size - dw) / 2.0,
        top: y + (size - dh) / 2.0,
        right: x + (size + dw) / 2.0,
        bottom: y + (size + dh) / 2.0,
    };
    // SAFETY: `context` is active and `bmp` belongs to its device.
    unsafe {
        context.DrawBitmap(
            bmp,
            Some(&dest),
            opacity,
            b::D2D1_INTERPOLATION_MODE_LINEAR,
            None,
            None,
        );
    }
    Ok(())
}

/// Icon box of an item: the bitmap (aspect-preserved inside `size`), cross-faded over the
/// loading tile while `icon_alpha` < 1; a generic document glyph when extraction failed;
/// the tile alone while the icon is still pending. `alpha` fades the whole thing. `cloud`: the
/// mark of a cloud file, over the bottom-left corner of the box as on Windows' desktop, a
/// third of the icon and at least 12 DIPs, in whole pixels; true: one such width to the right,
/// beside the arrow of a shortcut.
#[allow(clippy::too_many_arguments)]
fn draw_item_icon(
    session: &DrawingSession<'_>,
    theme: &Theme,
    brushes: &StateBrushes,
    bitmaps: &mut BitmapCache,
    icon_key: &str,
    icon: Option<&Image>,
    failed: bool,
    dimmed: bool,
    alpha: f32,
    icon_alpha: f32,
    x: f32,
    y: f32,
    size: f32,
    tile_radius: f32,
    cloud: Option<(CloudMark, bool)>,
    px: Px,
) -> Result<()> {
    let dim = if dimmed { 0.5 } else { 1.0 };
    let tile = |a: f32| {
        if a <= 0.0 {
            return;
        }
        session.fill_rounded_rect(
            &RoundedRect::uniform(Rect::from_xywh(x, y, size, size), tile_radius),
            brushes.a(with_alpha(theme.subtle_pressed, a)),
        );
    };
    if let Some(img) = icon {
        let icon_alpha = icon_alpha.clamp(0.0, 1.0);
        if icon_alpha < 1.0 && !failed {
            tile(alpha * (1.0 - icon_alpha));
        }
        let bmp = bitmaps.get_or_upload_native(session, icon_key, img)?;
        draw_bitmap_crisp(session, &bmp, img, x, y, size, dim * alpha * icon_alpha, px)?;
    } else if failed {
        // No icon obtainable (broken shortcut, missing handler): a generic document glyph
        // from Segoe Fluent Icons instead of a permanent grey tile.
        let glyph_format = TextFormat::new(crate::theme::font_icons(), size * 0.72)?
            .with_alignment(TextAlignment::Center)
            .with_paragraph_alignment(ParagraphAlignment::Center)
            .with_word_wrapping(WordWrapping::NoWrap);
        session.draw_text(
            "\u{E7C3}",
            &glyph_format,
            &Rect::from_xywh(x, y, size, size),
            brushes.a(with_alpha(theme.text_secondary, alpha)),
        );
    } else {
        // Placeholder while the icon loads.
        tile(alpha);
    }
    if let Some((mark, beside_arrow)) = cloud {
        let edge = ((size / 3.0).max(12.0) * px.scale).round();
        let picture = cloud_mark_picture(mark, edge as u32);
        let bmp = bitmaps.get_or_upload_native(session, &picture.0, &picture.1)?;
        let edge = edge / px.scale;
        let left = px.snap(x) + if beside_arrow { edge } else { 0.0 };
        let top = px.snap(y + size) - edge;
        draw_bitmap_crisp(session, &bmp, &picture.1, left, top, edge, dim * alpha, px)?;
    }
    Ok(())
}

/// Overlay scrollbar (Windows 11 / WinUI ScrollBar). Collapsed: a ControlStrong 2 DIP pill.
/// Expanded (`parts` > 0): the 12 DIP track fill (LayerFill stands in for the in-app acrylic)
/// with an arrow RepeatButton at each end — 8 px caret in ControlStrong, TextSecondary when
/// hovered / pressed, SubtleFill hover pill, 0.875 glyph scale while pressed — and the thumb
/// widened to 6 DIP on top. Widths, alphas and the parts reveal come from the caller's tweens.
fn draw_scrollbar(
    session: &DrawingSession<'_>,
    theme: &Theme,
    arrow_format: &TextFormat,
    width: f32,
    bar: ScrollbarDraw,
) -> Result<()> {
    if bar.alpha <= 0.0 || bar.width <= 0.0 {
        return Ok(());
    }
    let parts = (bar.parts.clamp(0.0, 1.0) * bar.alpha).clamp(0.0, 1.0);
    if parts > 0.0 && bar.band_h > 0.0 {
        let x = width - ScrollbarDraw::BAR_W;
        let track = Rect::from_xywh(x, bar.band_top, ScrollbarDraw::BAR_W, bar.band_h);
        let fill = session.create_solid_brush(with_alpha(theme.layer_fill, parts))?;
        session.fill_rounded_rect(
            &RoundedRect::uniform(track, ScrollbarDraw::BAR_W / 2.0),
            &fill,
        );
        let boxes = [
            Rect::from_xywh(
                x,
                bar.band_top,
                ScrollbarDraw::BAR_W,
                ScrollbarDraw::BUTTON_H,
            ),
            Rect::from_xywh(
                x,
                bar.band_top + bar.band_h - ScrollbarDraw::BUTTON_H,
                ScrollbarDraw::BAR_W,
                ScrollbarDraw::BUTTON_H,
            ),
        ];
        let glyphs = [ScrollbarDraw::ARROW_UP, ScrollbarDraw::ARROW_DOWN];
        for i in 0..2 {
            let box_r = boxes[i];
            let hover = bar.arrow_hover[i].clamp(0.0, 1.0);
            let pressed = bar.arrow_pressed[i];
            if pressed {
                // WinUI ScrollBarButtonBackgroundPressed is SubtleFillColorTertiary (the plan's
                // ControlStrong is the glyph colour, not the plate).
                let bg = session.create_solid_brush(with_alpha(theme.subtle_pressed, parts))?;
                session.fill_rounded_rect(&RoundedRect::uniform(box_r, 4.0), &bg);
            } else if hover > 0.0 {
                let bg =
                    session.create_solid_brush(with_alpha(theme.subtle_hover, hover * parts))?;
                session.fill_rounded_rect(&RoundedRect::uniform(box_r, 4.0), &bg);
            }
            let hot = if pressed { 1.0 } else { hover };
            let color = lerp(theme.control_strong, theme.text_secondary, hot);
            let glyph = session.create_solid_brush(with_alpha(color, parts))?;
            if pressed {
                let saved = session.transform();
                let centre = Vector2::new(
                    box_r.left + box_r.width() / 2.0,
                    box_r.top + box_r.height() / 2.0,
                );
                let s = ScrollbarDraw::ARROW_SCALE_PRESSED;
                session.set_transform(&(Matrix3x2::scale_around(s, s, centre) * saved));
                session.draw_text(glyphs[i], arrow_format, &box_r, &glyph);
                session.set_transform(&saved);
            } else {
                session.draw_text(glyphs[i], arrow_format, &box_r, &glyph);
            }
        }
    }
    let brush = session.create_solid_brush(with_alpha(theme.control_strong, bar.alpha))?;
    let w = bar
        .width
        .clamp(ScrollbarDraw::REST_WIDTH, ScrollbarDraw::EXPANDED_WIDTH);
    session.fill_rounded_rect(
        &RoundedRect::uniform(
            Rect::from_xywh(
                ScrollbarDraw::thumb_x(width, w),
                bar.thumb_y,
                w,
                bar.thumb_h,
            ),
            w / 2.0,
        ),
        &brush,
    );
    Ok(())
}

/// Locale for all fence text. DirectWrite fills Han, kana and Hangul from the font of this
/// locale; like Explorer, it follows the Windows display language, not PecoFence's, because
/// fences show file names. Traditional Chinese, Japanese and Korean get their own UI font;
/// everything else gets Microsoft YaHei UI (upstream's `en-us` would pick Yu Gothic UI and draw
/// Chinese names with Japanese glyph forms).
fn text_locale() -> &'static str {
    pecofence_core::i18n::han_for(pecofence_platform::locale::ui_language()).0
}

/// The fonts the fences' titles and the icons' names are drawn in, for [`prepare_text`].
pub struct TextFonts {
    title_face: Option<String>,
    title_weight: i32,
    label: (String, f32, i32),
}

impl TextFonts {
    /// As `FenceChrome::set_title_font` and `set_icon_title_font` take them: the titles'
    /// family (None: the built-in one) and weight, the names' family, size and weight (None:
    /// the built-in font).
    pub fn new(
        title_face: Option<String>,
        title_weight: Option<i32>,
        label: Option<(String, f32, i32)>,
    ) -> Self {
        let (family, size, weight) = label.unwrap_or(("Segoe UI".into(), 12.0, 400));
        let family = if family.eq_ignore_ascii_case("Segoe UI") {
            font_small().to_string()
        } else {
            family
        };
        Self {
            title_face,
            title_weight: title_weight.unwrap_or(600),
            label: (family, size.clamp(8.0, 40.0), weight),
        }
    }
}

/// Has DirectWrite lay out the start's texts on a thread of its own, in the fonts they are
/// drawn in, before the first fence is drawn: `first` (the fences' titles), after which
/// `done` is called on that thread, then `rest` (the icons' names), which nothing waits for.
/// The first time a process shapes a text with a font, DirectWrite opens that font's file
/// itself, for the tables its shaping library asks for (`DWriteFactory::OpenFontFile` under
/// `IDWriteTextLayout::GetMetrics`), and the file of the fallback font when the text has a
/// script the font lacks. Windows makes that open wait on a disk that is busy or while an
/// antivirus looks at the file: inside the first fence's title, on the UI thread, it took
/// 0.9 s on a Windows 10 PC that had just signed in (the semibold face), and the names of the
/// next fence 0.4 s (the regular face). The titles are laid out in both formats: they open
/// the two faces every start draws with, and the start waits for `done` with its message
/// loop running, for a time (`App::start_text_in`). The names may bring fallback fonts that
/// the first drawing does not need: they come after `done`, for whoever draws them later.
pub fn prepare_text(
    fonts: TextFonts,
    first: Vec<String>,
    rest: Vec<String>,
    done: Box<dyn FnOnce() + Send>,
) {
    let spawned = std::thread::Builder::new()
        .name("pecofence-text-layout".into())
        .spawn(move || {
            let started = std::time::Instant::now();
            // A DirectWrite factory of this thread's own: while it waits for a font's file
            // here, the shared factory's lock is free for the UI thread's texts.
            let own_factory = windows_canvas::isolate_text_on_this_thread()
                .map_err(|error| tracing::warn!(%error, "text: no DirectWrite factory of its own for the texts' thread; it uses the shared one"))
                .is_ok();
            let titles =
                FenceChrome::build_title_fonts(fonts.title_face.as_deref(), fonts.title_weight);
            let (family, size, weight) = &fonts.label;
            let label = FenceChrome::build_label_format(family, *size, FontWeight(*weight));
            for text in &first {
                if let Ok(titles) = &titles {
                    crate::text::measure_width(text, &titles.titles[1]);
                }
                if let Ok(label) = &label {
                    crate::text::measure_lines(text, label, 76.0);
                }
            }
            tracing::info!(
                texts = first.len(),
                ms = started.elapsed().as_secs_f32() * 1000.0,
                own_factory,
                "text: the fences' titles laid out on a thread of their own"
            );
            done();
            let started = std::time::Instant::now();
            test_text_font(*size);
            if let Ok(label) = &label {
                for text in &rest {
                    crate::text::measure_lines(text, label, 76.0);
                }
            }
            if !rest.is_empty() {
                tracing::info!(
                    texts = rest.len(),
                    ms = started.elapsed().as_secs_f32() * 1000.0,
                    "text: the icons' names laid out on a thread of their own"
                );
            }
        });
    if let Err(error) = spawned {
        // The first drawing pays for it, as before. (`done` went with the closure: the
        // caller's flag is set when it is dropped unrun, see `App::prepare_start_text`.)
        tracing::warn!(%error, "text: no thread to lay out the start's texts ahead");
    }
}

/// Debug builds: `PECOFENCE_TEST_TEXT_FONT` names a font family the texts' thread lays one
/// text out in before the names: a font no fence draws with, whose file the desktop tests
/// keep from opening (text-font-held.ps1 part other), to show that the UI thread's own texts
/// do not wait for that thread.
fn test_text_font(size: f32) {
    #[cfg(debug_assertions)]
    if let Ok(family) = std::env::var("PECOFENCE_TEST_TEXT_FONT") {
        let started = std::time::Instant::now();
        if let Ok(format) = FenceChrome::build_label_format(&family, size, FontWeight(400)) {
            crate::text::measure_lines("Peek fences", &format, 76.0);
        }
        tracing::info!(
            ms = started.elapsed().as_secs_f32() * 1000.0,
            "text: the test's font laid out on the texts' thread"
        );
    }
    #[cfg(not(debug_assertions))]
    let _ = size;
}

impl FenceChrome {
    /// Draws `text` in `rect` over its `edge` ([`text_edge`]).
    fn draw_caption(
        &self,
        session: &DrawingSession<'_>,
        text: &str,
        format: &TextFormat,
        rect: &Rect,
        brush: &Brush,
        edge: NameEdge,
    ) {
        self.draw_row_text(session, text, format, rect, brush, edge, None);
    }

    /// [`Self::draw_caption`] of a list or details row: a theme file's halo is one copy `below`
    /// the text.
    #[allow(clippy::too_many_arguments)]
    fn draw_row_text(
        &self,
        session: &DrawingSession<'_>,
        text: &str,
        format: &TextFormat,
        rect: &Rect,
        brush: &Brush,
        edge: NameEdge,
        below: Option<f32>,
    ) {
        // Shaped once for all passes and kept for the next frames: `draw_text` lays the text
        // out anew on every call.
        let Ok(layout) = self.layout(text, format, rect) else {
            session.draw_text(text, format, rect, brush);
            return;
        };
        let at = Vector2::new(rect.left, rect.top);
        self.draw_edge(session, ToolEdge(edge, below), &layout, text, format, at);
        session.draw_text_layout(at, &layout, brush);
    }

    /// The edge of `text` (laid out as `layout`), which is drawn at `at` afterwards: the shadow,
    /// then a theme file's halo (four ways; eight when it is wider than a DIP; or one copy as
    /// far below as the edge says).
    fn draw_edge(
        &self,
        session: &DrawingSession<'_>,
        ToolEdge(edge, below): ToolEdge,
        layout: &TextLayout,
        text: &str,
        format: &TextFormat,
        at: Vector2,
    ) {
        if let Some(shadow) = edge.shadow
            && let Ok(mut shadows) = self.text_shadows.try_borrow_mut()
        {
            let caption = NameText {
                layout,
                text,
                format,
            };
            shadows.draw(session, caption, at, shadow);
        }
        if let Some((color, width)) = edge.halo
            && let Ok(halo) = session.create_solid_brush(color)
        {
            let (mut ways, mut n) = halo_ways(width);
            if let Some(below) = below {
                (ways[0], n) = ((0.0, below), 1);
            }
            for (dx, dy) in &ways[..n] {
                session.draw_text_layout(Vector2::new(at.x + dx, at.y + dy), layout, &halo);
            }
        }
    }

    /// A glyph of the title row or the tab column, over the edge the title beside it has.
    #[allow(clippy::too_many_arguments)]
    fn draw_glyph(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        glyph: &str,
        format: &TextFormat,
        rect: &Rect,
        brush: &Brush,
        alpha: f32,
    ) {
        let edge = text_edge(theme, theme.text_primary, alpha, false);
        self.draw_caption(session, glyph, format, rect, brush, edge);
    }

    /// `text` shortened to `max_width` with an ellipsis, as worked out for an earlier frame.
    fn fit_width(&self, text: &str, format: &TextFormat, max_width: f32) -> String {
        match self.text_layouts.try_borrow_mut() {
            Ok(mut layouts) => layouts.fit_width(text, format, max_width),
            Err(_) => crate::text::fit_width(text, format, max_width),
        }
    }

    /// `text` laid out with `format` in `rect`, shaped for an earlier frame when it was drawn
    /// in a box of the same size.
    fn layout(&self, text: &str, format: &TextFormat, rect: &Rect) -> Result<TextLayout> {
        self.layout_in(text, format, rect.width(), rect.height())
    }

    /// [`Self::layout`] for a box given by its width and height. The rows of a script fence
    /// are all laid out at every frame of a scroll (their heights place the ones in view): the
    /// layouts of the frame before are used again.
    fn layout_in(
        &self,
        text: &str,
        format: &TextFormat,
        width: f32,
        height: f32,
    ) -> Result<TextLayout> {
        match self.text_layouts.try_borrow_mut() {
            Ok(mut layouts) => layouts.get(text, format, width, height),
            Err(_) => TextLayout::new(text, format, width, height),
        }
    }

    /// [`Self::layout_in`] for the text of a box that is typed in: with GDI's advances at
    /// `scale` pixels per DIP, so that each glyph stands where the editor that opens over the
    /// box (a Win32 EDIT control) draws it, and the text does not move when the box opens.
    fn layout_typed(
        &self,
        text: &str,
        format: &TextFormat,
        width: f32,
        scale: f32,
    ) -> Result<TextLayout> {
        match self.text_layouts.try_borrow_mut() {
            Ok(mut layouts) => layouts.get_gdi(text, format, width, f32::MAX, scale),
            Err(_) => TextLayout::new_gdi(text, format, width, f32::MAX, scale),
        }
    }

    /// The one line a text box at rest shows of `text`: all of it, or as much as fits `width`
    /// and an ellipsis. The cut is measured with the font's own advances, and GDI's can be
    /// wider: what is too long with them is cut once more. (Up to 2 DIPs stand in the box's
    /// padding.)
    fn fit_box_line(
        &self,
        text: &str,
        format: &TextFormat,
        width: f32,
        scale: f32,
    ) -> Result<String> {
        let shown = self.fit_width(text, format, width);
        let layout = self.layout_typed(&shown, format, box_edit::ONE_LINE, scale)?;
        let over = layout.metrics().width - width;
        Ok(match over > 2.0 {
            true => self.fit_width(text, format, (width - over).max(1.0)),
            false => shown,
        })
    }

    /// Drawing has gone quiet: lets go of what only new text shadows and new pictures of
    /// names need, and of the shadows and pictures nothing shows (`TextShadows::trim`,
    /// `NamePictures::trim`).
    pub fn trim(&self) {
        if let Ok(mut shadows) = self.text_shadows.try_borrow_mut() {
            shadows.trim();
        }
        if let Ok(mut names) = self.name_pictures.try_borrow_mut() {
            names.trim();
        }
    }

    /// The texts on screen whose shadows a new graphics device will need.
    pub fn shadow_texts(&self) -> ShadowTexts {
        (self.text_shadows.try_borrow()).map_or_else(|_| ShadowTexts::default(), |s| s.texts())
    }

    /// The device the shadows of `ahead` were made for takes over.
    pub fn take_over_shadows(&self, ahead: ShadowsAhead) {
        if let Ok(mut shadows) = self.text_shadows.try_borrow_mut() {
            shadows.take_over(ahead);
        }
    }

    /// Another theme took over: drops the masks of its text shadows.
    pub fn forget_text_shadows(&self) {
        if let Ok(mut shadows) = self.text_shadows.try_borrow_mut() {
            shadows.clear();
        }
    }

    /// The render stack was rebuilt: drops the kept text layouts. Direct2D keeps what it drew
    /// for a layout with the layout, so kept layouts held the old device's memory after a
    /// rebuild that should hand it back (the S15 memory check went from 15 to 20 MB).
    pub fn forget_text_layouts(&self) {
        // The rows of the note laid out last hold the old device's memory in the same way.
        if let Ok(mut rows) = self.note_rows_cache.try_borrow_mut() {
            *rows = None;
        }
        // The pictures of the names are bitmaps of the old device.
        if let Ok(mut names) = self.name_pictures.try_borrow_mut() {
            names.clear();
        }
        if let Ok(mut layouts) = self.text_layouts.try_borrow_mut() {
            let n = layouts.len();
            layouts.clear();
            tracing::debug!(
                layouts = n,
                "text layouts dropped with the old render stack"
            );
        }
    }

    pub fn new() -> Result<Self> {
        let locale = text_locale();
        // WinUI type ramp: Body Strong 14/600 for the title, Caption 12 (Small optical size) for
        // labels and the rolled item count, Body 14 for the empty state. No letter-spacing.
        let count_format = TextFormat::with_locale(font_small(), 12.0, FontWeight::NORMAL, locale)?
            .with_alignment(TextAlignment::Trailing)
            .with_paragraph_alignment(ParagraphAlignment::Center)
            .with_word_wrapping(WordWrapping::NoWrap);
        let label_font = RefCell::new(LabelFont {
            format: Self::build_label_format(font_small(), 12.0, FontWeight(400))?,
            row: Self::build_row_format(font_small(), 12.0, FontWeight(400), false)?,
            row_right: Self::build_row_format(font_small(), 12.0, FontWeight(400), true)?,
            family: "Segoe UI".to_string(),
            size: 12.0,
            weight: 400,
            line_h: DEFAULT_LABEL_LINE_H,
        });
        let glyph_format =
            TextFormat::with_locale(crate::theme::font_icons(), 12.0, FontWeight::NORMAL, locale)?
                .with_alignment(TextAlignment::Center)
                .with_paragraph_alignment(ParagraphAlignment::Center)
                .with_word_wrapping(WordWrapping::NoWrap);
        let sort_glyph_format =
            TextFormat::with_locale(crate::theme::font_icons(), 8.0, FontWeight::NORMAL, locale)?
                .with_alignment(TextAlignment::Center)
                .with_paragraph_alignment(ParagraphAlignment::Center)
                .with_word_wrapping(WordWrapping::NoWrap);
        let empty_format = TextFormat::with_locale(font_text(), 14.0, FontWeight::NORMAL, locale)?
            .with_alignment(TextAlignment::Center)
            .with_paragraph_alignment(ParagraphAlignment::Top)
            .with_word_wrapping(WordWrapping::Wrap);
        let title_glyph_format =
            TextFormat::with_locale(crate::theme::font_icons(), 14.0, FontWeight::NORMAL, locale)?
                .with_alignment(TextAlignment::Center)
                .with_paragraph_alignment(ParagraphAlignment::Center)
                .with_word_wrapping(WordWrapping::NoWrap);
        let group_format = TextFormat::with_locale(font_small(), 12.0, FontWeight(600), locale)?
            .with_alignment(TextAlignment::Leading)
            .with_paragraph_alignment(ParagraphAlignment::Center)
            .with_word_wrapping(WordWrapping::NoWrap);
        let badge_format = TextFormat::with_locale(font_small(), 11.0, FontWeight(600), locale)?
            .with_alignment(TextAlignment::Center)
            .with_paragraph_alignment(ParagraphAlignment::Center)
            .with_word_wrapping(WordWrapping::NoWrap);
        let folder_badge_format =
            TextFormat::with_locale(crate::theme::font_icons(), 10.0, FontWeight::NORMAL, locale)?
                .with_alignment(TextAlignment::Center)
                .with_paragraph_alignment(ParagraphAlignment::Center)
                .with_word_wrapping(WordWrapping::NoWrap);
        let tag_format = TextFormat::with_locale(font_text(), 13.0, FontWeight::NORMAL, locale)?
            .with_alignment(TextAlignment::Leading)
            .with_paragraph_alignment(ParagraphAlignment::Center)
            .with_word_wrapping(WordWrapping::NoWrap);
        let tool_text = |size: f32| -> Result<ToolText> {
            let k = size / TOOL_TEXT_SIZES[1];
            Ok(ToolText {
                body: Self::build_tool_format(font_text(), size, FontWeight::NORMAL, true)?,
                bold: Self::build_tool_format(font_text(), size, FontWeight(700), true)?,
                glyph: TextFormat::with_locale(
                    crate::theme::font_icons(),
                    12.0 * k,
                    FontWeight::NORMAL,
                    locale,
                )?
                .with_alignment(TextAlignment::Center)
                .with_paragraph_alignment(ParagraphAlignment::Center)
                .with_word_wrapping(WordWrapping::NoWrap),
                icon: TextFormat::with_locale(
                    crate::theme::font_icons(),
                    16.0 * k,
                    FontWeight::NORMAL,
                    locale,
                )?
                .with_alignment(TextAlignment::Leading)
                .with_paragraph_alignment(ParagraphAlignment::Top)
                .with_word_wrapping(WordWrapping::NoWrap),
                k,
            })
        };
        let tool_text = [
            tool_text(TOOL_TEXT_SIZES[0])?,
            tool_text(TOOL_TEXT_SIZES[1])?,
            tool_text(TOOL_TEXT_SIZES[2])?,
            tool_text(TOOL_TEXT_SIZES[3])?,
        ];
        // Wraps: 「fail.ps1 · Fehler bei der Ausführung um 5:01 (Exitcode 3)」 is wider than a
        // 300 DIP fence, and its end (the exit code) is what the line is for.
        let note_footer_format =
            TextFormat::with_locale(font_small(), 12.0, FontWeight::NORMAL, locale)?
                .with_alignment(TextAlignment::Leading)
                .with_paragraph_alignment(ParagraphAlignment::Top)
                .with_word_wrapping(WordWrapping::Wrap);
        let clock_time_format =
            Self::build_tool_format(font_display(), CLOCK_TIME_DIP, FontWeight(300), false)?;
        let clock_date_format =
            Self::build_tool_format(font_text(), CLOCK_DATE_DIP, FontWeight::NORMAL, true)?;
        let chrome = Self {
            title_fonts: RefCell::new(Self::build_title_fonts(None, 600)?),
            count_format,
            label_font,
            glyph_format,
            sort_glyph_format,
            empty_format,
            title_glyph_format,
            group_format,
            badge_format,
            folder_badge_format,
            tag_format,
            tool_text,
            note_footer_format,
            clock_time_format,
            clock_date_format,
            clock_fonts: RefCell::default(),
            row_fonts: RefCell::default(),
            text_shadows: RefCell::default(),
            name_pictures: RefCell::default(),
            glyph_fonts: RefCell::default(),
            text_layouts: RefCell::default(),
            edit_placed: RefCell::default(),
            edit_row: std::cell::Cell::new(None),
            note_rows_cache: RefCell::default(),
            flex: RefCell::default(),
            canvas: RefCell::default(),
        };
        // Labels follow the desktop's icon-title font from the start (12 px / 16 stays the
        // fallback when the system call fails).
        if let Some(f) = pecofence_platform::sysparams::icon_title_font() {
            let _ = chrome.set_icon_title_font(&f.family, f.size_dip, FontWeight(f.weight));
        }
        Ok(chrome)
    }

    /// `face` for every title size, or the built-in faces (the Small optical size at 12 px).
    fn build_title_fonts(face: Option<&str>, weight: i32) -> Result<TitleFonts> {
        let locale = text_locale();
        let format =
            |size: f32, weight: i32, align: TextAlignment| -> Result<TextFormat> {
                let built_in = if size < 13.0 {
                    font_small()
                } else {
                    font_text()
                };
                Ok(TextFormat::with_locale(
                    face.unwrap_or(built_in),
                    size,
                    FontWeight(weight),
                    locale,
                )?
                .with_alignment(align)
                .with_paragraph_alignment(ParagraphAlignment::Center)
                .with_word_wrapping(WordWrapping::NoWrap))
            };
        let sizes = [12.0, 14.0, 16.0, 18.0];
        let set = |weight: i32, align: TextAlignment| -> Result<[TextFormat; 4]> {
            Ok([
                format(sizes[0], weight, align)?,
                format(sizes[1], weight, align)?,
                format(sizes[2], weight, align)?,
                format(sizes[3], weight, align)?,
            ])
        };
        Ok(TitleFonts {
            titles: set(weight, TextAlignment::Leading)?,
            tabs: set(weight, TextAlignment::Center)?,
            tab_lists: set(FontWeight::NORMAL.0, TextAlignment::Leading)?,
            strip: format(sizes[0], weight, TextAlignment::Center)?.with_vertical_text(),
            face: face.map(str::to_string),
            weight,
            widths: RefCell::new(std::collections::HashMap::new()),
        })
    }

    /// A theme's title font (`face`, `weight`; None = Segoe UI Variable, semibold) for titles
    /// and tabs. Returns whether anything changed (the caller then lays the title rows out).
    pub fn set_title_font(&self, face: Option<&str>, weight: Option<i32>) -> Result<bool> {
        let weight = weight.unwrap_or(600);
        {
            let cur = self.title_fonts.borrow();
            if cur.face.as_deref() == face && cur.weight == weight {
                return Ok(false);
            }
        }
        *self.title_fonts.borrow_mut() = Self::build_title_fonts(face, weight)?;
        Ok(true)
    }

    /// Leading, top-aligned text of a tool fence, wrapped or on one line.
    fn build_tool_format(
        family: &str,
        size: f32,
        weight: FontWeight,
        wrap: bool,
    ) -> Result<TextFormat> {
        Ok(
            TextFormat::with_locale(family, size, weight, text_locale())?
                .with_alignment(TextAlignment::Leading)
                .with_paragraph_alignment(ParagraphAlignment::Top)
                .with_word_wrapping(if wrap {
                    WordWrapping::Wrap
                } else {
                    WordWrapping::NoWrap
                }),
        )
    }

    fn build_label_format(family: &str, size: f32, weight: FontWeight) -> Result<TextFormat> {
        Ok(
            TextFormat::with_locale(family, size, weight, text_locale())?
                .with_alignment(TextAlignment::Center)
                .with_paragraph_alignment(ParagraphAlignment::Top)
                .with_word_wrapping(WordWrapping::Wrap),
        )
    }

    fn build_row_format(
        family: &str,
        size: f32,
        weight: FontWeight,
        right: bool,
    ) -> Result<TextFormat> {
        let align = if right {
            TextAlignment::Trailing
        } else {
            TextAlignment::Leading
        };
        Ok(
            TextFormat::with_locale(family, size, weight, text_locale())?
                .with_alignment(align)
                .with_paragraph_alignment(ParagraphAlignment::Center)
                .with_word_wrapping(WordWrapping::NoWrap),
        )
    }

    /// Adopts the system icon-title font (`family` / `size` DIPs / `weight`) for labels and
    /// list rows, and re-measures the line height. "Segoe UI" maps to the Small optical size of
    /// Segoe UI Variable so the default keeps its Fluent look; any other family is used verbatim.
    /// Returns whether anything changed (the caller then re-fits labels and re-lays out).
    pub fn set_icon_title_font(&self, family: &str, size: f32, weight: FontWeight) -> Result<bool> {
        let size = size.clamp(8.0, 40.0);
        {
            let cur = self.label_font.borrow();
            if cur.family == family && cur.size == size && cur.weight == weight.0 {
                return Ok(false);
            }
        }
        let face = if family.eq_ignore_ascii_case("Segoe UI") {
            font_small()
        } else {
            family
        };
        let format = Self::build_label_format(face, size, weight)?;
        let line_h = TextLayout::new("Ag", &format, 10_000.0, 10_000.0)
            .map(|l| l.metrics().height.ceil())
            .unwrap_or(DEFAULT_LABEL_LINE_H)
            .max(1.0);
        // The old formats' layouts would never be asked for again.
        self.text_layouts.borrow_mut().clear();
        *self.label_font.borrow_mut() = LabelFont {
            format,
            row: Self::build_row_format(face, size, weight, false)?,
            row_right: Self::build_row_format(face, size, weight, true)?,
            family: family.to_string(),
            size,
            weight: weight.0,
            line_h,
        };
        Ok(true)
    }

    /// A number that differs when the name font does (family, size, weight).
    pub fn label_font_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let font = self.label_font.borrow();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&font.family, font.size.to_bits(), font.weight).hash(&mut h);
        h.finish()
    }

    /// Label text format (a cheap COM clone; borrow it for one fit / draw).
    pub fn label_format(&self) -> TextFormat {
        self.label_font.borrow().format.clone()
    }

    /// Label and row text size in DIPs (12 by default; Windows' text size makes it larger).
    pub fn label_size(&self) -> f32 {
        self.label_font.borrow().size
    }

    /// Font family of the labels and rows (Windows' icon title font, or the theme's).
    pub fn label_family(&self) -> String {
        self.label_font.borrow().family.clone()
    }

    /// One label line in DIPs for the current icon-title font (16 at the default 12 px).
    pub fn label_line_h(&self) -> f32 {
        self.label_font.borrow().line_h
    }

    /// The titles' font: the theme's face (None: the built-in Segoe UI Variable) and weight.
    pub fn title_font(&self) -> (Option<String>, i32) {
        let fonts = self.title_fonts.borrow();
        (fonts.face.clone(), fonts.weight)
    }

    /// Width of `title` on one line at title size `size`, in DIPs (kept per text and size).
    fn title_width(&self, title: &str, size: u8) -> f32 {
        const KEPT: usize = 256;
        let fonts = self.title_fonts.borrow();
        let key = (size.min(3), title.to_string());
        if let Some(w) = fonts.widths.borrow().get(&key) {
            return *w;
        }
        let started = std::time::Instant::now();
        let w = crate::text::measure_width(title, &fonts.titles[usize::from(size.min(3))]);
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        // The first title of a run, and any that took long: laying a text out reads what it
        // needs from the disk the first time (`prepare_text`).
        if ms >= 5.0 || fonts.widths.borrow().is_empty() {
            tracing::debug!(
                ms,
                size,
                "text: a title's width was laid out on the UI thread"
            );
        }
        let mut widths = fonts.widths.borrow_mut();
        if widths.len() >= KEPT {
            widths.clear();
        }
        widths.insert(key, w);
        w
    }

    /// Title at 12 / 14 / 16 / 18 px for the per-fence "title size" option (0 to 3).
    pub fn title_format(&self, size: u8) -> Ref<'_, TextFormat> {
        Ref::map(self.title_fonts.borrow(), |f| {
            &f.titles[usize::from(size.min(3))]
        })
    }

    /// Layout, drawing and tooltip fitting all use the same title size.
    pub fn tab_format(&self, size: u8) -> Ref<'_, TextFormat> {
        Ref::map(self.title_fonts.borrow(), |f| {
            &f.tabs[usize::from(size.min(3))]
        })
    }

    /// Width a match badge reading `text` adds to a tab pill, its gap to the caption included.
    pub fn tab_badge_width(&self, text: &str) -> f32 {
        (crate::text::measure_width(text, &self.badge_format) + 2.0 * TAB_BADGE_PAD)
            .max(TAB_BADGE_H)
            + TAB_BADGE_GAP
    }

    /// Single-line row text format (for fitting names to the name column).
    pub fn row_format(&self) -> Ref<'_, TextFormat> {
        Ref::map(self.label_font.borrow(), |f| &f.row)
    }

    /// "按时间分组" section caption format (12 px semibold, like the small title).
    pub fn group_format(&self) -> &TextFormat {
        &self.group_format
    }

    /// The room a rolled fence's count takes before the chevron: its text and 12 DIPs (the
    /// 4 DIPs before the chevron and a gap after the name), at least [`ROLLED_COUNT_W`].
    /// 「Elementos: 128」 is wider than 「128 项」.
    pub fn rolled_count_room(&self, caption: &str) -> f32 {
        (crate::text::measure_width(caption, &self.count_format) + 12.0)
            .ceil()
            .max(ROLLED_COUNT_W)
    }

    /// What a single title leaves free for the rolled count, whose box is `count_w` wide
    /// ([`header_count_width`]): a left-aligned title runs on to 12 DIPs before the count's
    /// text, a centred or right-aligned one keeps the whole box. The drawing and the app's
    /// hit testing (is the title cut, where does its name box go) both take it from here.
    pub fn rolled_count_reserve(
        &self,
        caption: &str,
        count_w: f32,
        align: pecofence_core::TitleAlign,
        tabs: usize,
    ) -> f32 {
        if count_w > 0.0 && tabs <= 1 && matches!(align, pecofence_core::TitleAlign::Left) {
            (crate::text::measure_width(caption, &self.count_format) + 4.0 + 12.0).min(count_w)
        } else {
            count_w
        }
    }

    /// Does a tab caption fit its pill of width `w` without ellipsis (tooltip decision)?
    pub fn tab_title_fits(
        &self,
        title: &str,
        w: f32,
        size: u8,
        (folder_icon, desktop_icon): (bool, bool),
        theme: &Theme,
    ) -> bool {
        let content_w = crate::text::measure_width(title, &self.tab_format(size))
            + tab_glyphs_w(folder_icon, desktop_icon);
        content_w <= (w - tab_text_inset(theme, w, content_w)).max(0.0)
    }

    /// Lays out the caption of a tab pill `w` DIPs wide, its `x` counted from the pill's left
    /// edge. With a folder glyph or a badge, they and the caption are centred in the pill as
    /// one group.
    fn tab_caption(
        &self,
        theme: &Theme,
        w: f32,
        title: &str,
        size: u8,
        (folder_icon, desktop_icon): (bool, bool),
        badge: Option<&str>,
    ) -> TabCaption {
        let fmt = &self.tab_format(size);
        let badge_w = badge.map_or(0.0, |b| self.tab_badge_width(b));
        let icon_w = tab_glyphs_w(folder_icon, desktop_icon);
        let title_w = crate::text::measure_width(title, fmt);
        let padding = tab_text_inset(theme, w - badge_w, title_w + icon_w);
        let caption_w = (w - badge_w - icon_w - padding).max(0.0);
        let fitted = crate::text::fit_width(title, fmt, caption_w);
        // An unelided caption keeps the width measured above.
        let shown_w = if badge.is_some() || icon_w > 0.0 {
            if fitted == title {
                title_w
            } else {
                crate::text::measure_width(&fitted, fmt)
            }
            .min(caption_w)
        } else {
            caption_w
        };
        TabCaption {
            x: icon_w + (w - icon_w - shown_w - badge_w) * 0.5,
            w: shown_w,
            fitted,
            badge_w,
        }
    }

    /// Where the caption's text starts in a tab pill `w` DIPs wide, counted from the pill's
    /// left edge, as drawn: after its glyphs, centred in its room. The name box opens there.
    pub fn tab_caption_text_x(
        &self,
        theme: &Theme,
        w: f32,
        title: &str,
        size: u8,
        glyphs: (bool, bool),
        badge: Option<&str>,
    ) -> f32 {
        let c = self.tab_caption(theme, w, title, size, glyphs, badge);
        let text_w = crate::text::measure_width(&c.fitted, &self.tab_format(size)).min(c.w);
        c.x + (c.w - text_w) * 0.5
    }

    /// The up button of a folder tab's pill at `x`, `w` wide, in a title-row strip: the square
    /// around its folder glyph, as drawn. The app hit-tests the same box.
    pub fn tab_up_box(
        &self,
        theme: &Theme,
        x: f32,
        w: f32,
        title: &str,
        size: u8,
        desktop_icon: bool,
        badge: Option<&str>,
    ) -> Rect {
        let caption = self.tab_caption(theme, w, title, size, (true, desktop_icon), badge);
        // The folder glyph comes first, the Task View glyph between it and the caption.
        glyph_up_square(
            tab_glyph_centre(x + caption.x - tab_icon_w(desktop_icon)),
            theme.title_height,
        )
    }

    /// Room a smart fence's count capsule takes at the right end of the title row (its gap
    /// before the chevron included).
    fn count_capsule_w(&self, count: &str) -> f32 {
        crate::text::measure_width(count, &self.badge_format) + COUNT_CAPSULE_PAD * 2.0 + 8.0
    }

    /// Where a smart fence's count capsule lies in a title row `width` x `title_h` (DIPs; the
    /// width without [`TitleDeco::end_w`]), as drawn: the pointer over it gets its infotip.
    pub fn count_capsule_box(&self, count: &str, width: f32, title_h: f32) -> Rect {
        let w = crate::text::measure_width(count, &self.badge_format) + COUNT_CAPSULE_PAD * 2.0;
        let right = TitleDeco::chevron_box(width, title_h).left - 2.0;
        Rect::from_xywh(
            right - w,
            ((title_h - COUNT_CAPSULE_H) * 0.5).round(),
            w,
            COUNT_CAPSULE_H,
        )
    }

    /// 智能栅栏: the count as a grey capsule right before the chevron's place, so it never reads
    /// as part of the name (mail apps show a folder's count the same way).
    #[allow(clippy::too_many_arguments)]
    fn draw_count_capsule(
        &self,
        session: &DrawingSession<'_>,
        foreground: &Theme,
        count: &str,
        width: f32,
        title_h: f32,
        alpha: f32,
    ) -> Result<()> {
        let r = self.count_capsule_box(count, width, title_h);
        // The capsule is the number's ground. Under a light number it is a dark wash, so the
        // number reads on a plate of any brightness: the light wash it was made the ground
        // lighter still (2.1 : 1 over the Windows 11 wallpaper in dark mode). Under a dark
        // number it stays the faint dark wash (ControlFillColorSecondary-like): dark text has
        // contrast to spare on every plate that takes it.
        let wash = if foreground.text_secondary.r > 0.5 {
            ColorF::from_rgba8(0, 0, 0, 0x38)
        } else {
            ColorF::from_rgba8(0, 0, 0, 0x0F)
        };
        let fill = session.create_solid_brush(with_alpha(wash, alpha))?;
        session.fill_rounded_rect(&RoundedRect::uniform(r, COUNT_CAPSULE_H * 0.5), &fill);
        let ink = session.create_solid_brush(with_alpha(foreground.text_secondary, alpha))?;
        let fx = text_edge(foreground, foreground.text_secondary, alpha, false);
        self.draw_caption(session, count, &self.badge_format, &r, &ink, fx);
        Ok(())
    }

    /// 智能栅栏: the folder glyph in `slot` with the 10 px magnifier over its lower right, in
    /// the accent. The folder is drawn with a clear disc around the magnifier, so its lines
    /// stop short of it over any title background; the magnifier is drawn twice half a DIP
    /// apart for the folder's weight.
    #[allow(clippy::too_many_arguments)]
    fn draw_badged_folder(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        slot: Rect,
        x: f32,
        title_h: f32,
        alpha: f32,
        folder: &Brush,
    ) -> Result<()> {
        let r = Rect::from_xywh(x + 8.0, title_h * 0.5 - 2.0, 12.0, 12.0);
        let center = Vector2::new(r.left + 6.0, r.top + 6.0);
        let layer = push_cut_out(session, slot, center, 7.5)?;
        let glyph = &self.title_glyph_format;
        self.draw_glyph(session, theme, "\u{E8B7}", glyph, &slot, folder, alpha);
        pop_strip_fade(session, layer);
        // `theme` is the title's foreground: the magnifier takes the accent as a link does,
        // in the shade that goes with the text picked for the plate.
        let accent = session.create_solid_brush(with_alpha(theme.mark_ink(), alpha))?;
        session.draw_text("\u{E721}", &self.folder_badge_format, &r, &accent);
        let r2 = Rect::from_xywh(r.left + 0.5, r.top, r.width(), r.height());
        session.draw_text("\u{E721}", &self.folder_badge_format, &r2, &accent);
        Ok(())
    }

    /// 筛选: the tag a filtered fence shows after its box closed (magnifier, the type in a chip
    /// of its own, the text, the count when not already in the capsule, ×), right before the
    /// capsule (or the chevron's place), and how much of it fits: the text is shortened to about
    /// 60 % of the row, then the parts give way in order (the text, the count, the type chip)
    /// down to the magnifier and ×, never past the title's left padding. None when not even
    /// those fit. The app hit-tests its × in the same box: the rightmost `TAG_CLEAR_W` DIPs.
    pub fn filter_tag_fit(
        &self,
        width: f32,
        title_h: f32,
        tag: (&str, &str, &str),
        title_count: Option<&str>,
    ) -> Option<TagFit> {
        let (kind, text, count) = tag;
        let capsule = title_count.map_or(0.0, |c| self.count_capsule_w(c));
        let right = TitleDeco::chevron_box(width, title_h).left - 2.0 - capsule;
        let room = right - TAG_LEFT_LIMIT;
        let kind_w = self.tag_kind_w(kind);
        let count_w = if count.is_empty() {
            0.0
        } else {
            8.0 + crate::text::measure_width(count, &self.count_format)
        };
        let ends = 22.0 + TAG_CLEAR_W;
        let text_room = (width * 0.6 - capsule).min(room) - ends - kind_w - count_w;
        let fitted = crate::text::fit_width(text, &self.tag_format, text_room.max(0.0));
        // A lone "…" says nothing: the text goes instead.
        let fitted = if fitted == "…" {
            String::new()
        } else {
            fitted
        };
        let fitted_w = crate::text::measure_width(&fitted, &self.tag_format);
        let shown_kind = !kind.is_empty();
        let shown_count = !count.is_empty();
        [
            (fitted, fitted_w, shown_count, shown_kind),
            (String::new(), 0.0, shown_count, shown_kind),
            (String::new(), 0.0, false, shown_kind),
            (String::new(), 0.0, false, false),
        ]
        .into_iter()
        .map(|(text, text_w, count, kind)| {
            let w =
                ends + text_w + if count { count_w } else { 0.0 } + if kind { kind_w } else { 0.0 };
            (
                w,
                TagFit {
                    rect: Rect::from_xywh(right - w, ((title_h - TAG_H) * 0.5).round(), w, TAG_H),
                    text,
                    count,
                    kind,
                },
            )
        })
        .find(|(w, _)| *w <= room)
        .map(|(_, fit)| fit)
    }

    /// The tag in the row that 筛选 takes beside a left tab column `rail` DIPs wide
    /// (`filter_tag_fit`): that row has no chevron at its right end.
    pub fn rail_tag_fit(&self, width: f32, rail: f32, tag: (&str, &str, &str)) -> Option<TagFit> {
        let row = width - rail + TitleDeco::CHEVRON_W;
        let mut fit = self.filter_tag_fit(row, RAIL_MIDDLE * 2.0, tag, None)?;
        (fit.rect.left, fit.rect.right) = (fit.rect.left + rail, fit.rect.right + rail);
        Some(fit)
    }

    /// How wide a title row `row` DIPs wide has to be to show all of the filter `tag` too
    /// (`filter_tag_fit`); `end_w`: what stands between the tag and the chevron.
    pub fn row_with_tag(
        &self,
        row: f32,
        end_w: f32,
        (kind, text, count): (&str, &str, &str),
    ) -> f32 {
        let count_w = match count {
            "" => 0.0,
            _ => 8.0 + crate::text::measure_width(count, &self.count_format),
        };
        let text_w = crate::text::measure_width(text, &self.tag_format);
        let tag = 22.0 + TAG_CLEAR_W + self.tag_kind_w(kind) + text_w + count_w;
        (row + tag + 6.0).max(tag / 0.6 + end_w).ceil() + 1.0
    }

    /// The type chip's room in the tag (its gap after it included); 0 without a type.
    fn tag_kind_w(&self, kind: &str) -> f32 {
        if kind.is_empty() {
            0.0
        } else {
            crate::text::measure_width(kind, &self.badge_format) + 12.0 + 6.0
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_filter_tag(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        fit: &TagFit,
        tag: (&str, &str, &str),
        alpha: f32,
    ) -> Result<()> {
        let kind = if fit.kind { tag.0 } else { "" };
        let count = if fit.count { tag.2 } else { "" };
        let text = &fit.text;
        let r = fit.rect;
        // The filter box, as small as its text: a field in the colour of the mode with the
        // text of a text box. (Accent text on a wash of the accent did not read on glass.)
        let [field, ink, grey] = match theme.mode {
            crate::theme::ThemeMode::Dark => [0x32, 0xFF, 0xC5],
            crate::theme::ThemeMode::Light => [0xFB, 0x1B, 0x5F],
        }
        .map(|v| ColorF::from_rgba8(v, v, v, 0xFF));
        let brush = |c: ColorF, a: f32| session.create_solid_brush(with_alpha(c, a * alpha));
        let shape = RoundedRect::uniform(r, TAG_H * 0.5);
        session.fill_rounded_rect(&shape, &brush(field, 0.82)?);
        let px = Px::new(scale);
        session.draw_rounded_rect(&px.ring(r, TAG_H * 0.5), &brush(ink, 0.12)?, px.hair());
        let (ink, grey) = (brush(ink, 1.0)?, brush(grey, 1.0)?);
        let plain = NameEdge {
            halo: None,
            shadow: None,
        };
        session.draw_text(
            "\u{E721}",
            &self.glyph_format,
            &Rect::from_xywh(r.left + 4.0, r.top, 18.0, TAG_H),
            &grey,
        );
        // The type in a chip of its own, a step stronger than the tag's wash.
        let kind_w = self.tag_kind_w(kind);
        if kind_w > 0.0 {
            let chip = Rect::from_xywh(r.left + 22.0, r.top + 3.0, kind_w - 6.0, TAG_H - 6.0);
            let strong = session.create_solid_brush(with_alpha(theme.accent, 0.22 * alpha))?;
            session.fill_rounded_rect(&RoundedRect::uniform(chip, (TAG_H - 6.0) * 0.5), &strong);
            self.draw_caption(session, kind, &self.badge_format, &chip, &ink, plain);
        }
        let text_x = r.left + 22.0 + kind_w;
        let text_w = crate::text::measure_width(text, &self.tag_format);
        self.draw_caption(
            session,
            text,
            &self.tag_format,
            &Rect::from_xywh(text_x, r.top, text_w + 2.0, TAG_H),
            &ink,
            plain,
        );
        if !count.is_empty() {
            let cw = crate::text::measure_width(count, &self.count_format);
            let gap = if text.is_empty() { 0.0 } else { 8.0 };
            self.draw_caption(
                session,
                count,
                &self.count_format,
                &Rect::from_xywh(text_x + text_w + gap, r.top, cw + 2.0, TAG_H),
                &grey,
                plain,
            );
        }
        // Cancel (E711): a click clears the filter.
        session.draw_text(
            "\u{E711}",
            &self.sort_glyph_format,
            &Rect::from_xywh(r.right - TAG_CLEAR_W, r.top, TAG_CLEAR_W - 4.0, TAG_H),
            &grey,
        );
        Ok(())
    }

    /// Lays out a single title (no tab strip) in a title row `width` wide that keeps `reserve`
    /// DIPs free for the rolled item count: where its unit (the folder glyph, the title) starts,
    /// the fitted title and the room the title gets. A smart fence's `count` capsule and a
    /// filter `tag` sit at the right end; the title gives way first, they stay whole. Drawing
    /// and the app's hit tests share it.
    #[allow(clippy::too_many_arguments)]
    fn lone_title_place(
        &self,
        title: &str,
        count: Option<&str>,
        tag: Option<(&str, &str, &str)>,
        size: u8,
        align: pecofence_core::TitleAlign,
        width: f32,
        deco: TitleDeco,
        reserve: f32,
    ) -> (f32, String, f32) {
        let fmt = &self.title_format(size);
        let start = if deco.up_at_left() {
            16.0 + TitleDeco::UP_W
        } else {
            16.0
        };
        let glyph_w = deco.glyphs_w();
        // The view button's place and a locked fence's lock glyph's slot are kept before the
        // chevron: what sits at the right end (the capsule, the tag) is laid out in a row that
        // much narrower. The rolled count (`reserve`) stands in the view button's place.
        // A smart fence's count is a capsule at the right end, before the chevron.
        let tag_w = tag
            .and_then(|t| self.filter_tag_fit(width - deco.end_w(), 0.0, t, count))
            .map_or(0.0, |f| f.rect.width() + 6.0);
        let end = width
            - TITLE_RIGHT_RESERVE
            - deco.lock_w()
            - deco.view_w().max(reserve)
            - tag_w
            - count.map_or(0.0, |c| self.count_capsule_w(c));
        let title_w = (end - start - glyph_w).max(0.0);
        let fitted = crate::text::fit_width(title, fmt, title_w);
        let unit_w = glyph_w + crate::text::measure_width(&fitted, fmt).min(title_w);
        (aligned_x(align, width, start, end, unit_w), fitted, title_w)
    }

    /// The narrowest title row (DIPs) in which a single `title` still shows its first two
    /// characters before the ellipsis (the whole title when it is no longer than three), after
    /// its glyphs and before whatever sits at the right end: the chevron's room, the lock
    /// glyph's slot of a locked fence and a smart fence's `count` capsule, as
    /// `lone_title_place` takes them off the title. A fence sized narrower than this showed
    /// only 「…」 for a name. (A filter tag is not counted: it comes and goes with the filter.)
    pub fn lone_title_min_width(
        &self,
        title: &str,
        count: Option<&str>,
        size: u8,
        deco: TitleDeco,
    ) -> f32 {
        let shown: String = if title.chars().count() > 3 {
            title.chars().take(2).chain(std::iter::once('…')).collect()
        } else {
            title.to_string()
        };
        self.lone_title_width(&shown, count, size, deco)
    }

    /// The title row (DIPs) in which a single `title` shows whole, with the same glyphs and
    /// right end as [`Self::lone_title_min_width`]: a rolled fence as wide as its name
    /// (`rollUp.compactRolled`, GitHub #242).
    pub fn lone_title_width(
        &self,
        title: &str,
        count: Option<&str>,
        size: u8,
        deco: TitleDeco,
    ) -> f32 {
        // One DIP of slack: the fit compares the measured width with the room it is given.
        deco.title_x()
            + crate::text::measure_width(title, &self.title_format(size)).ceil()
            + 1.0
            + TITLE_RIGHT_RESERVE
            + deco.end_w()
            + count.map_or(0.0, |c| self.count_capsule_w(c))
    }

    /// `deco` as a single title in a row `width` DIPs wide can show it: the view button's place
    /// gives way when it would leave the name less than its first two characters (a fence one
    /// icon wide; its menu has 视图), and then the lock glyph's slot. That is a
    /// fence sized to its narrowest and locked afterwards: the lock keeps it from being
    /// widened, so the glyph cannot ask for room, and the name says more than the mark (the
    /// fence still refuses drags; its menu says 「解除锁定」).
    pub fn lone_deco_in(
        &self,
        title: &str,
        count: Option<&str>,
        size: u8,
        width: f32,
        mut deco: TitleDeco,
    ) -> TitleDeco {
        let short = |deco| width < self.lone_title_min_width(title, count, size, deco);
        deco.view = deco.view && !short(deco);
        deco.locked = deco.locked && !short(deco);
        deco
    }

    /// The up button of a single folder title inside a subfolder: the square around its folder
    /// glyph, which moves with the title's alignment. The app hit-tests the same box.
    #[allow(clippy::too_many_arguments)]
    pub fn lone_up_box(
        &self,
        title: &str,
        tag: Option<(&str, &str, &str)>,
        size: u8,
        align: pecofence_core::TitleAlign,
        width: f32,
        deco: TitleDeco,
        reserve: f32,
        title_h: f32,
    ) -> Rect {
        let deco = TitleDeco {
            folder_icon: true,
            up_button: true,
            search_glyph: false,
            ..deco
        };
        let (x, _, _) = self.lone_title_place(title, None, tag, size, align, width, deco, reserve);
        glyph_up_square(x + 8.0, title_h)
    }

    /// The Task View glyph of a single title laid out with `deco` (its infotip names the
    /// desktops), as drawn: the slot after the folder glyph's.
    #[allow(clippy::too_many_arguments)]
    pub fn lone_desktop_box(
        &self,
        title: &str,
        count: Option<&str>,
        tag: Option<(&str, &str, &str)>,
        size: u8,
        align: pecofence_core::TitleAlign,
        width: f32,
        deco: TitleDeco,
        reserve: f32,
        title_h: f32,
    ) -> Rect {
        let (x, _, _) = self.lone_title_place(title, count, tag, size, align, width, deco, reserve);
        let x = x + if deco.folder_icon {
            TitleDeco::ICON_W
        } else {
            0.0
        };
        // The glyph's slot as drawn: 20 DIPs from 2 before its place.
        Rect::from_xywh(x - 2.0, 0.0, 20.0, title_h)
    }

    /// Where the text of a single title laid out with `deco` stands, as drawn, for its name
    /// box: its left edge, its width as shown, and the width of the room it is aligned in
    /// (which starts at `deco.title_x()`).
    #[allow(clippy::too_many_arguments)]
    pub fn lone_title_text_span(
        &self,
        title: &str,
        count: Option<&str>,
        tag: Option<(&str, &str, &str)>,
        size: u8,
        align: pecofence_core::TitleAlign,
        width: f32,
        deco: TitleDeco,
        reserve: f32,
    ) -> (f32, f32, f32) {
        let (x, fitted, room_w) =
            self.lone_title_place(title, count, tag, size, align, width, deco, reserve);
        let text_w = crate::text::measure_width(&fitted, &self.title_format(size)).min(room_w);
        (x + deco.glyphs_w(), text_w, room_w)
    }

    /// Is a single title laid out with `deco` drawn cut short (it ends in an ellipsis)? Its
    /// infotip then shows all of it, as a cut tab caption's does.
    #[allow(clippy::too_many_arguments)]
    pub fn lone_title_cut(
        &self,
        title: &str,
        count: Option<&str>,
        tag: Option<(&str, &str, &str)>,
        size: u8,
        align: pecofence_core::TitleAlign,
        width: f32,
        deco: TitleDeco,
        reserve: f32,
    ) -> bool {
        let (_, fitted, _) =
            self.lone_title_place(title, count, tag, size, align, width, deco, reserve);
        fitted != title
    }

    /// Width a caption gets in a row of a `rail_w` DIP left tab column: after the colour dot's
    /// room when any tab has a colour and the folder glyph's when any tab has one, before the
    /// badge and the portal up button.
    pub fn rail_title_room(
        &self,
        rail_w: f32,
        colored: bool,
        (folders, desktops): (bool, bool),
        badge: Option<&str>,
        up: bool,
    ) -> f32 {
        let row_w = (rail_w - RAIL_ROW_INSET - RAIL_ROW_RIGHT).max(0.0);
        let text_left = rail_text_left(colored, folders, desktops);
        let badge_w = badge.map_or(0.0, |b| self.tab_badge_width(b) - TAB_BADGE_GAP);
        let badge_gap = if badge_w > 0.0 { 6.0 } else { 0.0 };
        let up_w = if up { 26.0 } else { 0.0 };
        (row_w - text_left - 8.0 - badge_w - badge_gap - up_w).max(0.0)
    }

    /// Caption format of a left tab column row: semibold for the shown tab.
    fn rail_title_format(&self, size: u8, active: bool) -> Ref<'_, TextFormat> {
        let i = usize::from(size.min(3));
        Ref::map(self.title_fonts.borrow(), |f| {
            if active {
                &f.titles[i]
            } else {
                &f.tab_lists[i]
            }
        })
    }

    /// `title` shows whole in `room` DIPs of a left tab column row.
    pub fn rail_title_fits(&self, title: &str, room: f32, size: u8, active: bool) -> bool {
        crate::text::measure_width(title, &self.rail_title_format(size, active)) <= room
    }

    /// Draws the chrome into a `width` x `height` DIP area whose origin is (0, 0). `scale` is
    /// the DIP→device-pixel factor (hairline snapping); `state` carries the sampled fades.
    /// The keyboard focus mark on the title row, drawn over a finished [`FenceChrome::draw`]:
    /// the fence has the keyboard and none of its icons can carry the mark (rolled up, or
    /// nothing in it). The icons' FocusVisual around the title row, around the shown tab's
    /// pill in a strip, or around the shown tab's row when the tabs stand at the left.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_title_focus(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        width: f32,
        height: f32,
        tabs: &[TabDraw<'_>],
        style: FenceStyle,
    ) -> Result<()> {
        let _shift = RowShift::new(session, title_row_dy(style, theme, scale, height));
        let title_h = theme.title_height.min(height);
        let rail_tab = tabs
            .iter()
            .find(|t| t.active)
            .filter(|_| tabs.len() > 1 && style.tab_rail > 0.0);
        let row = if let Some(t) = rail_tab {
            // A row of the column: `x` and `w` are its top and height (`draw_tab_list`).
            Rect::from_xywh(
                RAIL_ROW_INSET,
                t.x,
                (style.tab_rail - RAIL_ROW_INSET - RAIL_ROW_RIGHT).max(0.0),
                t.w,
            )
        } else if tabs.len() > 1 && style.tab_rail > 0.0 {
            Rect::from_xywh(
                4.0,
                4.0,
                (style.tab_rail - 8.0).max(0.0),
                (height - 8.0).max(0.0),
            )
        } else if let Some(t) = tabs.iter().find(|t| t.active).filter(|_| tabs.len() > 1) {
            let inset = if theme.liquid_glass { 4.0 } else { 6.0 };
            Rect::from_xywh(t.x, inset, t.w, (title_h - inset * 2.0).max(0.0))
        } else {
            Rect::from_xywh(4.0, 4.0, (width - 8.0).max(0.0), (title_h - 8.0).max(0.0))
        };
        let outer = session.create_solid_brush(theme.focus_outer)?;
        let inner = session.create_solid_brush(theme.focus_inner)?;
        draw_focus_visual(session, Px::new(scale), row, &outer, &inner);
        Ok(())
    }

    /// `rolled_up` is the state the fence is rolling to (or resting in) and `roll_t` the roll
    /// progress 0 (expanded) ..= 1 (rolled) that turns the chevron. `bitmaps` holds the
    /// uploaded wallpaper crop and the acrylic noise tile across frames.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        session: &DrawingSession<'_>,
        bitmaps: &mut BitmapCache,
        theme: &Theme,
        scale: f32,
        width: f32,
        height: f32,
        backdrop: Backdrop<'_>,
        title: &str,
        title_count: Option<&str>,
        filter_tag: Option<(&str, &str, &str)>,
        caption: Option<&str>,
        rolled_up: bool,
        roll_t: f32,
        opacity: f32,
        tabs: &[TabDraw<'_>],
        pill: Option<(f32, f32)>,
        deco: TitleDeco,
        state: TitleState,
        style: FenceStyle,
    ) -> Result<()> {
        session.clear(ColorF::TRANSPARENT);
        let px = Px::new(scale);
        // Per-fence opacity: <1 thins the layer over the glass, >1 adds a solid veil on top.
        let opacity = opacity.clamp(0.4, 1.8);
        // The plate is the whole surface, or only the part below the title row while title on
        // hover keeps that row folded away (the compositor clip cuts the surface at its top).
        // A fully transparent fence fades the whole plate with `plate_a`.
        let plate_top = state.plate_top.clamp(0.0, (height - 1.0).max(0.0));
        let plate_top_rest = state.plate_top_rest.clamp(0.0, (height - 1.0).max(0.0));
        let plate_a = 1.0 - state.plate_clear.clamp(0.0, 1.0);
        // A row at the bottom (`FenceStyle::title_below`) is folded away there.
        let outer = if style.title_below {
            Rect::from_xywh(0.0, 0.0, width, height - plate_top)
        } else {
            Rect::from_xywh(0.0, plate_top, width, height - plate_top)
        };
        let radius = if style.strip.is_some() {
            theme.strip_radius
        } else {
            (theme.corner_radius)
                .min(width.min(outer.height()) * 0.5)
                .max(0.0)
        };
        // Title-row reveal ("title on hover"); a rolled fence always shows its title row.
        let title_a = if rolled_up {
            1.0
        } else {
            state.title.clamp(0.0, 1.0)
        };
        let title_h = theme.title_height.min(height);
        let pill_a = state.hover * title_a;
        // Two or more tabs on the left: the column is the title bar, there is no title row.
        let column = style.tab_rail > 0.0 && tabs.len() > 1;

        if plate_a > 0.0 {
            draw_plate(
                session,
                bitmaps,
                theme,
                scale,
                width,
                height,
                outer,
                plate_top_rest,
                radius,
                &backdrop,
                opacity,
                plate_a,
                pill_a,
                state.hover,
                style,
                state.edge_top && outer.top <= 0.0,
            )?;
        }
        if style.strip.is_some() {
            let area = (width, height);
            return self.draw_strip(
                session, &backdrop, theme, scale, area, title, opacity, style,
            );
        }
        // From here on the title row is drawn, as it stands at the top. One at the bottom is
        // moved down as a whole: the session for everything that draws through it, the
        // rectangle of the fence on the screen for what samples the wallpaper under a control
        // (`header_foreground`).
        let row_dy = title_row_dy(style, theme, scale, height);
        let _shift = RowShift::new(session, row_dy);
        let mut backdrop = backdrop;
        if let Backdrop::GpuGlass { rect, .. } = &mut backdrop {
            rect[1] += (row_dy * scale).round() as i32;
        }

        // No header band, no divider: the title sits directly on the glass. Hovering a
        // single-title fence shows an inset pill (SubtleFill, 83 ms fade), never a full-width
        // strip; a tab strip gets its feedback from the individual tab pills instead.
        if pill_a > 0.0 && tabs.len() <= 1 {
            let row = Rect::from_xywh(4.0, 4.0, (width - 8.0).max(0.0), (title_h - 8.0).max(0.0));
            if theme.liquid_glass {
                draw_header_glass(session, &backdrop, theme, scale, 1, row, 0.28, pill_a)?;
            } else {
                let pill = session.create_solid_brush(with_alpha(theme.subtle_hover, pill_a))?;
                session.fill_rounded_rect(
                    &RoundedRect::uniform(row, header_control_radius(theme, row)),
                    &pill,
                );
            }
        }

        if state.merge_hint > 0.0 {
            // Drag-to-merge target: accent wash over the title row plus the selection ring,
            // fading in over 83 ms and out over 167 ms.
            let a = state.merge_hint.min(1.0);
            let wash = session.create_solid_brush(with_alpha(theme.drop_highlight, a))?;
            // Over the left tab column when that is the title bar.
            let row = if column {
                Rect::from_xywh(
                    4.0,
                    4.0,
                    (style.tab_rail - 8.0).max(0.0),
                    (height - 8.0).max(0.0),
                )
            } else {
                Rect::from_xywh(4.0, 4.0, (width - 8.0).max(0.0), (title_h - 8.0).max(0.0))
            };
            let radius = header_control_radius(theme, row);
            if theme.liquid_glass {
                draw_header_glass(session, &backdrop, theme, scale, 2, row, 0.5, a)?;
            }
            session.fill_rounded_rect(&RoundedRect::uniform(row, radius), &wash);
            let ring = session.create_solid_brush(with_alpha(theme.selection_stroke, a))?;
            session.draw_rounded_rect(&px.ring(row, radius), &ring, px.hair());
        }
        // A test-only marker lets a lossless screen recording locate the actually
        // presented window independently of GetWindowRect and render submission times.
        #[cfg(debug_assertions)]
        if title == "运动探针" && pecofence_core::brand::var_os("PECOFENCE_PRESENT_PROBE").is_some()
        {
            let marker = session.create_solid_brush(ColorF::new(1.0, 0.0, 1.0, 1.0))?;
            session.fill_rect(
                &Rect::from_xywh(width * 0.5 - 2.0, height * 0.5 + 6.0 - row_dy, 4.0, 4.0),
                &marker,
            );
        }
        if column {
            self.draw_tab_list(
                session,
                &backdrop,
                theme,
                scale,
                opacity,
                style.tint,
                tabs,
                pill,
                style.tab_rail,
                height,
                1.0 - roll_t.clamp(0.0, 1.0),
                deco,
                state,
            )?;
            // ChevronLeft (E76B) collapses the fence to its column, revealed with the column's
            // hover like the title row's chevron. A collapsed column has none (a tab click
            // expands it): the chevron turns as it fades out with the collapse, and back in
            // as the fence expands.
            let rows_end = tabs.iter().map(|t| t.x + t.w).fold(0.0, f32::max);
            // A column that scrolls ends where its part in view does.
            let rows_end = state
                .strip_clip
                .map_or(rows_end, |clip| rows_end.min(clip.right));
            // The chevron's room is above the rows (`FenceStyle::rail_chevron_first`).
            let rows_start = style.rail_chevron_first.then(|| {
                let start = tabs.iter().map(|t| t.x).fold(f32::MAX, f32::min);
                state.strip_clip.map_or(start, |clip| start.max(clip.left))
            });
            // 锁定位置和大小: the lock glyph before the chevron, gone with it once the fence is
            // collapsed to the column (no room under the last tab there).
            if deco.locked {
                let box_r = TitleDeco::rail_lock_box(style.tab_rail, height, rows_end, rows_start);
                let lock_a = state.lock * (1.0 - roll_t.clamp(0.0, 1.0));
                self.draw_lock(
                    session, &backdrop, theme, scale, opacity, style.tint, box_r, lock_a,
                )?;
            }
            // 筛选: its tag, in the row it has above the content beside the column.
            if let Some(tag) = filter_tag
                && let Some(fit) = self.rail_tag_fit(width, style.tab_rail, tag)
            {
                let open = 1.0 - roll_t.clamp(0.0, 1.0);
                self.draw_filter_tag(session, theme, scale, &fit, tag, open)?;
            }
            // The view button on the chevron's other side.
            if let Some(view) = state.view {
                let open = 1.0 - roll_t.clamp(0.0, 1.0);
                self.draw_view_button(
                    session, &backdrop, theme, scale, opacity, style.tint, view, open,
                )?;
            }
            if style.hide_count_and_chevron {
                return Ok(());
            }
            let chevron_a = rail_chevron_alpha(state.hover, roll_t);
            let box_r = TitleDeco::rail_chevron_box(style.tab_rail, height, rows_end, rows_start);
            return self.draw_chevron(
                session, &backdrop, theme, scale, opacity, style.tint, box_r, "\u{E76B}",
                chevron_a, state, roll_t,
            );
        }
        if title_a <= 0.0 {
            // "鼠标悬停时才显示标题栏": the glass and rim stay, the title row stays empty.
            return Ok(());
        }
        // Title text; leave room for the roll-up chevron on the right, ellipsize the rest.
        // A locked fence keeps the lock glyph's slot before the chevron, a fence of icons the
        // view button's place: a smart fence's capsule and a filter tag are laid out in a row
        // that much narrower. The rolled count stands in the view button's place.
        let (lock_w, end_w) = (deco.lock_w(), deco.end_w());
        let title_width = self
            .title_width(title, style.title_size)
            .min((width - deco.title_x() - TITLE_RIGHT_RESERVE - end_w).max(1.0));
        let sample_x = aligned_x(
            style.title_align,
            width,
            deco.title_x(),
            width - TITLE_RIGHT_RESERVE - end_w,
            title_width,
        );
        let foreground = header_foreground(
            &backdrop,
            theme,
            5,
            Rect::from_xywh(sample_x, 0.0, title_width, title_h),
            scale,
            opacity,
            style.tint,
        );
        // The fence's own 「标题颜色」, else the theme's title colour, else the text colour.
        let title_ink = style
            .title_color
            .unwrap_or_else(|| foreground.title_ink(foreground.text_primary));
        let text = session.create_solid_brush(with_alpha(title_ink, title_a))?;
        let secondary =
            session.create_solid_brush(with_alpha(foreground.text_secondary, title_a))?;
        let tertiary = session.create_solid_brush(with_alpha(foreground.text_tertiary, title_a))?;
        let title_format = &self.title_format(style.title_size);
        // Rolled plate: the item count sits before the chevron so a rolled fence still tells
        // you what is inside (it fades out as the fence expands), unless the user hid it.
        let caption = caption.filter(|_| !style.hide_count_and_chevron);
        let count_a = state.count.clamp(0.0, 1.0) * title_a;
        let count_w = match caption {
            Some(caption) if rolled_up || count_a > 0.0 => header_count_width(
                width - lock_w,
                tabs.len(),
                deco.title_x(),
                self.rolled_count_room(caption),
            ),
            _ => 0.0,
        };
        // The title's ellipsis point moves with the caption fade instead of stepping when
        // the fade ends: the reserve is the caption's width scaled by its alpha (held at the
        // full width while rolling up, so the caption never fades in over the title).
        // The count is right-aligned in its box (`ROLLED_COUNT_W`, room for 「128 items」). A
        // left-aligned title runs on to 12 DIPs before the count's text: beside 「3 项」 it was
        // cut 40 DIPs early. Centred and right-aligned titles keep the whole box, which the
        // app places their glyphs with (`header_count_width`).
        let count_room = match caption {
            Some(text) => self.rolled_count_reserve(text, count_w, style.title_align, tabs.len()),
            _ => count_w,
        };
        let title_reserve = if caption.is_some() {
            count_room * count_a.max(if rolled_up { 1.0 } else { 0.0 })
        } else {
            0.0
        };
        // The roll-up chevron: shown while rolled or rolling, otherwise on hover, never when the
        // user hid it.
        let chevron_shown = if style.hide_count_and_chevron {
            0.0
        } else if rolled_up || roll_t > 0.0 || state.peek > 0.0 {
            1.0
        } else {
            state.hover.clamp(0.0, 1.0)
        };
        if tabs.len() > 1 {
            let strip_fade = match state.strip_clip {
                Some(clip) => {
                    // The view button comes with the pointer anywhere over the fence.
                    let shown = chevron_shown.max(state.view.map_or(0.0, |v| v.alpha));
                    Some(push_strip_fade(session, clip, title_h, shown)?)
                }
                None => None,
            };
            let inset = if theme.liquid_glass { 4.0 } else { 6.0 };
            let pill_h = (title_h - inset * 2.0).max(0.0);
            let tab_rect = |x, w| Rect::from_xywh(x, inset, w, pill_h);
            let marker = |x: f32, w: f32, color: ColorF, alpha: f32| -> Result<()> {
                let marker_w = (w - 24.0).clamp(0.0, 20.0);
                if marker_w > 0.0 {
                    let brush = session.create_solid_brush(with_alpha(color, alpha))?;
                    session.fill_rounded_rect(
                        &RoundedRect::uniform(
                            Rect::from_xywh(
                                x + (w - marker_w) * 0.5,
                                title_h - inset - 3.0,
                                marker_w,
                                2.0,
                            ),
                            1.0,
                        ),
                        &brush,
                    );
                }
                Ok(())
            };
            // Paint the resting lenses first; the moving selection must stay above them.
            if theme.liquid_glass {
                for tab in tabs.iter().filter(|t| !t.dragging) {
                    if tab.active && pill.is_none() {
                        continue;
                    }
                    draw_header_glass(
                        session,
                        &backdrop,
                        theme,
                        scale,
                        tab.key,
                        tab_rect(tab.x, tab.w),
                        0.16 + 0.32 * tab.hover + 0.3 * tab.drop_target,
                        title_a * tab.alpha.clamp(0.0, 1.0),
                    )?;
                }
            }
            if let Some((x, w)) = pill {
                let rect = tab_rect(x, w);
                if theme.liquid_glass {
                    draw_header_glass(session, &backdrop, theme, scale, 0, rect, 0.78, title_a)?;
                } else {
                    let fill =
                        session.create_solid_brush(with_alpha(theme.tab_active_fill, title_a))?;
                    session.fill_rounded_rect(
                        &RoundedRect::uniform(rect, header_control_radius(theme, rect)),
                        &fill,
                    );
                }
                let color = tabs
                    .iter()
                    .find(|t| t.active)
                    .and_then(|t| t.color)
                    // The accent in the shade that goes with the text picked for the plate,
                    // as a link has it: the mode's own shade was light on a light plate in
                    // dark mode over a bright wallpaper (1.5 : 1).
                    .unwrap_or_else(|| foreground.mark_ink());
                marker(x, w, color, title_a)?;
            }
            // A dragged tab (lens, marker and caption) is always above its neighbours, and
            // what it passes over is not drawn under it: its fill is see-through, and two
            // names on top of each other read as neither.
            let mut under_drag = match tabs.iter().find(|t| t.dragging) {
                Some(d) => {
                    let (from, to) = tabs
                        .iter()
                        .fold((d.x, d.x + d.w), |(a, b), t| (a.min(t.x), b.max(t.x + t.w)));
                    let bounds = Rect::from_xywh(from, 0.0, to - from, title_h);
                    Some(push_span_gap(session, bounds, (d.x, d.x + d.w), false)?)
                }
                None => None,
            };
            for tab in tabs
                .iter()
                .filter(|t| !t.dragging)
                .chain(tabs.iter().filter(|t| t.dragging))
            {
                if tab.dragging
                    && let Some(brush) = under_drag.take()
                {
                    pop_strip_fade(session, brush);
                }
                let ta = title_a * tab.alpha.clamp(0.0, 1.0);
                if ta <= 0.0 {
                    continue;
                }
                let rect = tab_rect(tab.x, tab.w);
                let radius = header_control_radius(theme, rect);
                if pill.is_none() && (tab.active || tab.pressed || tab.dragging) {
                    if theme.liquid_glass {
                        let amount = if tab.pressed && !tab.dragging {
                            0.94
                        } else {
                            0.78
                        };
                        draw_header_glass(session, &backdrop, theme, scale, 0, rect, amount, ta)?;
                    } else {
                        let fill =
                            session.create_solid_brush(with_alpha(theme.tab_active_fill, ta))?;
                        session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &fill);
                    }
                } else if !theme.liquid_glass && tab.hover > 0.0 && !tab.active {
                    let fill = session
                        .create_solid_brush(with_alpha(theme.subtle_hover, tab.hover * ta))?;
                    session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &fill);
                }
                if tab.drop_target > 0.0 {
                    let a = tab.drop_target.min(1.0) * ta;
                    let fill = session.create_solid_brush(with_alpha(theme.selection_fill, a))?;
                    session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &fill);
                    let ring = session.create_solid_brush(with_alpha(theme.selection_stroke, a))?;
                    session.draw_rounded_rect(&px.ring(rect, radius), &ring, px.hair());
                }
                let fmt = &self.tab_format(tab.title_size);
                let icon_w = tab_glyphs_w(tab.folder_icon, tab.desktop_icon);
                // The Task View glyph sits right before the caption, the folder glyph before it.
                let desktop_w = tab_icon_w(tab.desktop_icon);
                let TabCaption {
                    x: caption_dx,
                    w: shown_w,
                    fitted,
                    badge_w,
                } = self.tab_caption(
                    theme,
                    tab.w,
                    tab.title,
                    tab.title_size,
                    (tab.folder_icon, tab.desktop_icon),
                    tab.badge,
                );
                let caption_x = tab.x + caption_dx;
                // A persistent marker identifies the selected tab even on uniform wallpaper. It
                // stays under the glyph and caption when a badge widens the pill.
                let (marker_x, marker_w) = if tab.badge.is_some() {
                    let w = tab.w - badge_w;
                    (caption_x - icon_w + (icon_w + shown_w - w) * 0.5, w)
                } else {
                    (tab.x, tab.w)
                };
                if pill.is_none() && tab.active {
                    let color = tab.color.unwrap_or_else(|| foreground.mark_ink());
                    marker(marker_x, marker_w, color, ta)?;
                } else if !tab.active
                    && let Some(color) = tab.color
                {
                    marker(marker_x, marker_w, color, ta * 0.7)?;
                }
                let shown_on = lens_opacity(theme, opacity, tab.active);
                let foreground =
                    header_foreground(&backdrop, theme, tab.key, rect, scale, shown_on, style.tint);
                let color = if tab.pressed && !tab.dragging {
                    foreground.text_tertiary
                } else {
                    tab.title_color.unwrap_or_else(|| {
                        foreground.title_ink(if tab.active || tab.drop_target >= 0.5 {
                            foreground.text_primary
                        } else {
                            foreground.text_secondary
                        })
                    })
                };
                // The shown tab's caption and glyph fade in after its folder changed; the
                // pill and the marker stay.
                let ca = if tab.active {
                    ta * (1.0 - state.swap.clamp(0.0, 1.0))
                } else {
                    ta
                };
                let brush = session.create_solid_brush(with_alpha(color, ca))?;
                let fx = text_edge(&foreground, color, ca, false);
                let glyph = |glyph: &str, slot: &Rect, brush: &Brush| {
                    let format = &self.title_glyph_format;
                    self.draw_glyph(session, &foreground, glyph, format, slot, brush, ca);
                };
                if tab.desktop_icon {
                    let slot =
                        Rect::from_xywh(caption_x - TAB_ICON_W - 2.0, 0.0, TAB_ICON_W, title_h);
                    glyph(DESKTOP_GLYPH, &slot, &brush);
                }
                if tab.folder_icon {
                    let slot = Rect::from_xywh(caption_x - icon_w - 2.0, 0.0, TAB_ICON_W, title_h);
                    if tab.up_button {
                        // Inside a subfolder the folder glyph is the up button: Up (Segoe
                        // Fluent E74A) in the caption's ink, with the lone portal button's
                        // hover fill and pressed look in a square around it.
                        let box_r =
                            glyph_up_square(tab_glyph_centre(caption_x - desktop_w), title_h);
                        draw_up_box_fill(session, &backdrop, theme, scale, box_r, state, ta)?;
                        let ink = session.create_solid_brush(with_alpha(
                            if state.up_pressed {
                                foreground.text_tertiary
                            } else {
                                color
                            },
                            ca,
                        ))?;
                        glyph("\u{E74A}", &slot, &ink);
                    } else {
                        // At the root the shown tab's glyph opens the folder in Explorer.
                        if tab.active {
                            let box_r = glyph_up_square(tab_glyph_centre(caption_x), title_h);
                            draw_up_box_fill(session, &backdrop, theme, scale, box_r, state, ta)?;
                        }
                        glyph("\u{E8B7}", &slot, &brush);
                    }
                }
                self.draw_caption(
                    session,
                    &fitted,
                    fmt,
                    &Rect::from_xywh(caption_x, 0.0, shown_w, title_h),
                    &brush,
                    fx,
                );
                if let Some(badge) = tab.badge {
                    let r = Rect::from_xywh(
                        caption_x + shown_w + TAB_BADGE_GAP,
                        ((title_h - TAB_BADGE_H) * 0.5).round(),
                        badge_w - TAB_BADGE_GAP,
                        TAB_BADGE_H,
                    );
                    let fill = session.create_solid_brush(with_alpha(theme.accent, ta))?;
                    session.fill_rounded_rect(&RoundedRect::uniform(r, TAB_BADGE_H * 0.5), &fill);
                    // TextOnAccentFillColorPrimary: black on the light dark-mode accent,
                    // white on the deep light-mode one.
                    let on_accent = if theme.mode == crate::theme::ThemeMode::Dark {
                        ColorF::from_rgba8(0, 0, 0, 0xFF)
                    } else {
                        ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF)
                    };
                    let text = session.create_solid_brush(with_alpha(on_accent, ta))?;
                    session.draw_text(badge, &self.badge_format, &r, &text);
                }
            }
            if let Some(brush) = under_drag.take() {
                pop_strip_fade(session, brush);
            }
            if let Some(brush) = strip_fade {
                pop_strip_fade(session, brush);
            }
        } else {
            // The name and glyph of a fence that just went to another folder fade in.
            let swap_a = title_a * (1.0 - state.swap.clamp(0.0, 1.0));
            if state.swap > 0.0 {
                text.set_color(with_alpha(title_ink, swap_a));
                secondary.set_color(with_alpha(foreground.text_secondary, swap_a));
            }
            if deco.up_at_left() {
                // Up (Segoe Fluent E74A) in a 28×28 box: transparent at rest, SubtleFill
                // fading in on hover, SubtleFillColorTertiary + tertiary glyph while pressed.
                let box_r = TitleDeco::up_box(title_h);
                draw_up_box_fill(session, &backdrop, theme, scale, box_r, state, title_a)?;
                let brush = if state.up_pressed {
                    &tertiary
                } else {
                    &secondary
                };
                let format = &self.glyph_format;
                self.draw_glyph(
                    session,
                    &foreground,
                    "\u{E74A}",
                    format,
                    &box_r,
                    brush,
                    swap_a,
                );
            }
            // The folder glyph travels with the title to the chosen alignment; a separate up
            // button stays at the far left.
            let (mut x, fitted, title_w) = self.lone_title_place(
                title,
                title_count,
                filter_tag,
                style.title_size,
                style.title_align,
                width,
                deco,
                title_reserve,
            );
            let glyph = |glyph: &str, slot: &Rect, brush: &Brush| {
                let format = &self.title_glyph_format;
                self.draw_glyph(session, &foreground, glyph, format, slot, brush, swap_a);
            };
            if deco.folder_icon {
                // Folder glyph (E8B7) aligned with the title baseline. Inside a subfolder it is
                // the up button (E74A), as in a folder tab; at the root it opens the folder in
                // Explorer, with the same hover fill and pressed look.
                let slot = Rect::from_xywh(x - 2.0, 0.0, 20.0, title_h);
                // 智能栅栏: the folder with a magnifier badge, not a button (a smart fence shows
                // no folder of its own to open).
                if deco.search_glyph && !deco.up_button {
                    self.draw_badged_folder(
                        session,
                        &foreground,
                        slot,
                        x,
                        title_h,
                        title_a,
                        &secondary,
                    )?;
                } else {
                    let box_r = glyph_up_square(x + 8.0, title_h);
                    draw_up_box_fill(session, &backdrop, theme, scale, box_r, state, title_a)?;
                    glyph(
                        if deco.up_button {
                            "\u{E74A}"
                        } else {
                            "\u{E8B7}"
                        },
                        &slot,
                        if state.up_pressed {
                            &tertiary
                        } else {
                            &secondary
                        },
                    );
                }
                x += TitleDeco::ICON_W;
            }
            if deco.desktop_icon {
                let slot = Rect::from_xywh(x - 2.0, 0.0, 20.0, title_h);
                glyph(DESKTOP_GLYPH, &slot, &secondary);
                x += TitleDeco::ICON_W;
            }
            let fx = text_edge(&foreground, title_ink, swap_a, false);
            self.draw_caption(
                session,
                &fitted,
                title_format,
                &Rect::from_xywh(x, 0.0, title_w, title_h),
                &text,
                fx,
            );
            if state.swap > 0.0 {
                // The chevron and the lock after this use the same brushes at full strength.
                text.set_color(with_alpha(title_ink, title_a));
                secondary.set_color(with_alpha(foreground.text_secondary, title_a));
            }
            // 智能栅栏: the number of files shown, in its capsule at the right end.
            if let Some(count) = title_count {
                self.draw_count_capsule(
                    session,
                    &foreground,
                    count,
                    width - end_w,
                    title_h,
                    title_a,
                )?;
            }
            if let Some(tag) = filter_tag
                && let Some(fit) = self.filter_tag_fit(width - end_w, title_h, tag, title_count)
            {
                self.draw_filter_tag(session, theme, scale, &fit, tag, title_a)?;
            }
        }
        if count_a > 0.0
            && count_w > 0.0
            && let Some(caption) = caption
        {
            let count_rect = Rect::from_xywh(
                width - TitleDeco::CHEVRON_W - TitleDeco::CHEVRON_RIGHT_MARGIN - lock_w - count_w,
                0.0,
                count_w - 4.0,
                title_h,
            );
            let foreground =
                header_foreground(&backdrop, theme, 6, count_rect, scale, opacity, style.tint);
            let count =
                session.create_solid_brush(with_alpha(foreground.text_tertiary, count_a))?;
            let fx = text_edge(&foreground, foreground.text_tertiary, count_a, false);
            self.draw_caption(
                session,
                caption,
                &self.count_format,
                &count_rect,
                &count,
                fx,
            );
        }

        // 锁定位置和大小: the lock glyph in its slot before the chevron's box.
        if deco.locked {
            let box_r = TitleDeco::lock_box(width, title_h);
            let lock_a = state.lock * title_a;
            self.draw_lock(
                session, &backdrop, theme, scale, opacity, style.tint, box_r, lock_a,
            )?;
        }

        // Chevron (Segoe Fluent Icons ChevronUp E70E, turned 180° by the roll progress so it
        // points down once rolled — WinUI Expander rotates its chevron with the height) in a
        // 32×32 button box: revealed with the title-row hover (83 ms), always visible while
        // rolled so the state stays discoverable (tertiary at rest, secondary as the row is
        // hovered); per-control hover pill and pressed fill like a Fluent transparent icon
        // button.
        // `rolled_up` is the target state: while an expand is still rolling (`roll_t` > 0)
        // the chevron stays fully shown until the height has settled, so an expand started
        // with the pointer off the title row (context menu, keyboard) does not pop it to the
        // hover alpha on its first frame.
        // The view button in its place before the lock and the chevron.
        if let Some(view) = state.view {
            self.draw_view_button(
                session, &backdrop, theme, scale, opacity, style.tint, view, title_a,
            )?;
        }
        if style.hide_count_and_chevron {
            return Ok(());
        }
        let chevron_a = chevron_shown * title_a;
        let box_r = TitleDeco::chevron_box(width, title_h);
        // A row at the bottom opens the fence upward: ChevronDown (E70D) through the same
        // half turn, so it points up once rolled and down, where it rolls to, while open. A
        // docked fence rolls to its edge of the screen: ChevronLeft or ChevronRight.
        let glyph = match style.dock {
            Some(pecofence_core::HorizontalAnchor::Right) => "\u{E76C}",
            Some(pecofence_core::HorizontalAnchor::Left) => "\u{E76B}",
            None if style.title_below => "\u{E70D}",
            None => "\u{E70E}",
        };
        self.draw_chevron(
            session, &backdrop, theme, scale, opacity, style.tint, box_r, glyph, chevron_a, state,
            roll_t,
        )
    }

    /// How high `name` is from top to bottom (DIPs), and as it is drawn: with a hair space after
    /// each upright character, which else stand on each other without any.
    fn strip_text(&self, name: &str) -> (f32, String) {
        let mut text = String::new();
        let mut chars = name.trim().chars().peekable();
        while let Some(c) = chars.next() {
            text.push(c);
            if upright(c) && chars.peek().is_some_and(|next| *next != ' ') {
                text.push('\u{200A}');
            }
        }
        let fonts = self.title_fonts.borrow();
        let h = TextLayout::new(&text, &fonts.strip, DOCK_STRIP_W, 10_000.0)
            .map_or(0.0, |l| l.metrics().height);
        (h, text)
    }

    /// Height (DIPs) of the strip of a docked fence named `name`.
    pub fn strip_height(&self, name: &str) -> f32 {
        let (text, _) = self.strip_text(name);
        (text + 2.0 * DOCK_STRIP_PAD)
            .ceil()
            .clamp(*DOCK_STRIP_H.start(), *DOCK_STRIP_H.end())
    }

    /// The strip of a docked fence over its plate: the name from top to bottom, cut with an
    /// ellipsis where it does not fit, or a grip line for a fence without one. It looks the same
    /// at rest, under the pointer and while its fence is open beside it.
    #[allow(clippy::too_many_arguments)]
    fn draw_strip(
        &self,
        session: &DrawingSession<'_>,
        backdrop: &Backdrop<'_>,
        theme: &Theme,
        scale: f32,
        (width, height): (f32, f32),
        name: &str,
        opacity: f32,
        style: FenceStyle,
    ) -> Result<()> {
        if theme.liquid_glass && style.tint.is_none() {
            // Clear glass this narrow has nothing to show but its rim: a light wash is its body.
            let wash = with_alpha(theme.tab_active_fill, STRIP_WASH * opacity);
            let body = session.create_solid_brush(wash)?;
            session.fill_rect(&Rect::from_xywh(0.0, 0.0, width, height), &body);
        }
        let area = Rect::from_xywh(0.0, DOCK_STRIP_PAD, width, height - 2.0 * DOCK_STRIP_PAD);
        let foreground = header_foreground(backdrop, theme, 11, area, scale, opacity, style.tint);
        let ink = style
            .title_color
            .unwrap_or_else(|| foreground.title_ink(foreground.text_primary));
        let text = session.create_solid_brush(ink)?;
        let name = name.trim();
        if name.is_empty() {
            let (w, h) = (3.0, 28.0);
            let line = Rect::from_xywh((width - w) * 0.5, (height - h) * 0.5, w, h);
            session.fill_rounded_rect(&RoundedRect::uniform(line, w * 0.5), &text);
            return Ok(());
        }
        let (mut h, mut shown) = self.strip_text(name);
        let mut kept: Vec<char> = name.chars().collect();
        // Arabic and Hebrew run from the bottom to the top here: their end, where the ellipsis
        // belongs, is at the top (the mark after it says so).
        let to_top = name.chars().any(|c| ('\u{590}'..'\u{900}').contains(&c));
        let end = if to_top { "…\u{200F}" } else { "…" };
        while h > area.height() + 0.5 && kept.pop().is_some() {
            (h, shown) = self.strip_text(&(kept.iter().collect::<String>() + end));
        }
        // Turned Latin and Cyrillic letters have their middle left of the line's.
        let turned = !to_top && !name.chars().any(upright);
        let dx = if turned {
            (0.5 * scale).round() / scale
        } else {
            0.0
        };
        let area = Rect::from_xywh(area.left + dx, area.top, width, area.height());
        let fx = text_edge(&foreground, ink, 1.0, false);
        let format = &self.title_fonts.borrow().strip;
        self.draw_caption(session, &shown, format, &area, &text, fx);
        Ok(())
    }

    /// The lock glyph of a locked fence in its slot `box_r` at opacity `alpha`, in the
    /// secondary text colour of what lies behind it.
    #[allow(clippy::too_many_arguments)]
    fn draw_lock(
        &self,
        session: &DrawingSession<'_>,
        backdrop: &Backdrop<'_>,
        theme: &Theme,
        scale: f32,
        opacity: f32,
        tint: Option<ColorF>,
        box_r: Rect,
        alpha: f32,
    ) -> Result<()> {
        if alpha <= 0.0 {
            return Ok(());
        }
        let foreground = header_foreground(backdrop, theme, 8, box_r, scale, opacity, tint);
        let alpha = alpha.min(1.0);
        let ink = session.create_solid_brush(with_alpha(foreground.text_secondary, alpha))?;
        let format = &self.glyph_format;
        self.draw_glyph(
            session,
            &foreground,
            LOCK_GLYPH,
            format,
            &box_r,
            &ink,
            alpha,
        );
        Ok(())
    }

    /// The view button in its box: the up button's hover and pressed fills, its glyph in the
    /// secondary text colour of what lies behind it (tertiary while pressed).
    #[allow(clippy::too_many_arguments)]
    fn draw_view_button(
        &self,
        session: &DrawingSession<'_>,
        backdrop: &Backdrop<'_>,
        theme: &Theme,
        scale: f32,
        opacity: f32,
        tint: Option<ColorF>,
        view: ViewButton,
        title_a: f32,
    ) -> Result<()> {
        let alpha = (view.alpha * title_a).min(1.0);
        if alpha <= 0.0 {
            return Ok(());
        }
        let r = view.rect;
        draw_button_fill(
            session,
            backdrop,
            theme,
            scale,
            9,
            r,
            view.hover,
            view.pressed,
            alpha,
        )?;
        let foreground = header_foreground(backdrop, theme, 10, r, scale, opacity, tint);
        let color = if view.pressed {
            foreground.text_tertiary
        } else {
            foreground.text_secondary
        };
        let ink = session.create_solid_brush(with_alpha(color, alpha))?;
        let format = &self.glyph_format;
        self.draw_glyph(session, &foreground, view.glyph, format, &r, &ink, alpha);
        Ok(())
    }

    /// The roll chevron (`glyph`, turned 180° by the roll progress `roll_t`) in its 32×32
    /// button box at opacity `chevron_a`: per-control hover pill and pressed fill like a Fluent
    /// transparent icon button, tertiary at rest and secondary as its row is hovered.
    #[allow(clippy::too_many_arguments)]
    fn draw_chevron(
        &self,
        session: &DrawingSession<'_>,
        backdrop: &Backdrop<'_>,
        theme: &Theme,
        scale: f32,
        opacity: f32,
        tint: Option<ColorF>,
        box_r: Rect,
        glyph: &str,
        chevron_a: f32,
        state: TitleState,
        roll_t: f32,
    ) -> Result<()> {
        if chevron_a <= 0.0 {
            return Ok(());
        }
        let foreground = header_foreground(backdrop, theme, 7, box_r, scale, opacity, tint);
        if theme.liquid_glass && (state.chevron_pressed || state.chevron_hover > 0.0) {
            draw_header_glass(
                session,
                backdrop,
                theme,
                scale,
                4,
                box_r,
                if state.chevron_pressed { 0.85 } else { 0.45 },
                chevron_a
                    * if state.chevron_pressed {
                        1.0
                    } else {
                        state.chevron_hover
                    },
            )?;
        } else if state.chevron_pressed {
            let pill = session.create_solid_brush(with_alpha(theme.subtle_pressed, chevron_a))?;
            session.fill_rounded_rect(&RoundedRect::uniform(box_r, 4.0), &pill);
        } else if state.chevron_hover > 0.0 {
            let pill = session.create_solid_brush(with_alpha(
                theme.subtle_hover,
                state.chevron_hover * chevron_a,
            ))?;
            session.fill_rounded_rect(&RoundedRect::uniform(box_r, 4.0), &pill);
        }
        let color = if state.chevron_pressed {
            foreground.text_tertiary
        } else {
            lerp(
                foreground.text_tertiary,
                foreground.text_secondary,
                state.hover,
            )
        };
        let brush = session.create_solid_brush(with_alpha(color, chevron_a))?;
        let saved = session.transform();
        let centre = Vector2::new(
            box_r.left + box_r.width() / 2.0,
            box_r.top + box_r.height() / 2.0,
        );
        let turn = chevron_turn(roll_t, state.peek);
        session.set_transform(&(Matrix3x2::rotation_around(chevron_angle(turn), centre) * saved));
        let format = &self.glyph_format;
        self.draw_glyph(
            session,
            &foreground,
            glyph,
            format,
            &box_r,
            &brush,
            chevron_a,
        );
        session.set_transform(&saved);
        Ok(())
    }

    /// Draws a left tab column `rail_w` DIPs wide down the whole window (`height`): the fence's
    /// title bar when its tabs are on the left. Each tab is a 32 DIP row inset 4 DIPs from the
    /// window edge (WinUI NavigationView items), a hairline separates neighbours, the shown tab
    /// is semibold on the selection fill (`pill` while it glides to a newly selected tab), and
    /// a tab's own colour is a 6 DIP dot before its name. `expanded` (1 - roll progress) fades
    /// the line between the column and the items and the shown tab's selection fill, semibold
    /// caption and up button: a fence collapsed to the column shows its tabs alike.
    #[allow(clippy::too_many_arguments)]
    fn draw_tab_list(
        &self,
        session: &DrawingSession<'_>,
        backdrop: &Backdrop<'_>,
        theme: &Theme,
        scale: f32,
        opacity: f32,
        tint: Option<ColorF>,
        tabs: &[TabDraw<'_>],
        pill: Option<(f32, f32)>,
        rail_w: f32,
        height: f32,
        expanded: f32,
        deco: TitleDeco,
        state: TitleState,
    ) -> Result<()> {
        let px = Px::new(scale);
        // Hairlines that show on the ground.
        let dark = theme.on_dark();
        let line = |alpha: f32| {
            if dark {
                ColorF::new(1.0, 1.0, 1.0, alpha)
            } else {
                ColorF::new(0.0, 0.0, 0.0, alpha)
            }
        };
        // The divider stops short of the window's rounded corners.
        let expanded = expanded.clamp(0.0, 1.0);
        if expanded > 0.0 {
            let inset = theme.corner_radius.max(8.0);
            let brush = session.create_solid_brush(line(0.18 * expanded))?;
            session.fill_rect(
                &Rect::from_xywh(
                    px.snap(rail_w) - px.hair(),
                    inset,
                    px.hair(),
                    (height - inset * 2.0).max(0.0),
                ),
                &brush,
            );
        }
        let row = |y: f32, h: f32| {
            Rect::from_xywh(
                RAIL_ROW_INSET,
                y,
                (rail_w - RAIL_ROW_INSET - RAIL_ROW_RIGHT).max(0.0),
                h,
            )
        };
        // A column too short for its rows scrolls: the rows are cut to the part in view.
        let rail_fade = match state.strip_clip {
            Some(clip) => Some(push_rail_fade(session, clip, rail_w)?),
            None => None,
        };
        let separator = session.create_solid_brush(line(if dark { 0.16 } else { 0.13 }))?;
        for pair in tabs.windows(2) {
            if pair[0].dragging || pair[1].dragging {
                continue;
            }
            let r = row(pair[0].x, pair[0].w);
            let y = px.snap((pair[0].x + pair[0].w + pair[1].x) * 0.5);
            let a = pair[0].alpha.min(pair[1].alpha).clamp(0.0, 1.0);
            if a > 0.0 {
                separator.set_color(line(if dark { 0.16 } else { 0.13 } * a));
                session.fill_rect(
                    &Rect::from_xywh(r.left + 10.0, y, (r.width() - 20.0).max(0.0), px.hair()),
                    &separator,
                );
            }
        }
        let selected = |rect: Rect, a: f32| -> Result<()> {
            if theme.liquid_glass {
                draw_header_glass(session, backdrop, theme, scale, 0, rect, 0.78, a)
            } else {
                let fill = session.create_solid_brush(with_alpha(theme.tab_active_fill, a))?;
                session.fill_rounded_rect(
                    &RoundedRect::uniform(rect, header_control_radius(theme, rect)),
                    &fill,
                );
                Ok(())
            }
        };
        if let Some((y, h)) = pill {
            selected(row(y, h), expanded)?;
        }
        let colored = tabs.iter().any(|t| t.color.is_some());
        let folders = tabs.iter().any(|t| t.folder_icon);
        let desktops = tabs.iter().any(|t| t.desktop_icon);
        let text_left = rail_text_left(colored, folders, desktops);
        // A dragged tab is always above its neighbours, and the rows it passes over are not
        // drawn under it (see the title row's strip).
        let mut under_drag = match tabs.iter().find(|t| t.dragging) {
            Some(d) => {
                let (from, to) = tabs
                    .iter()
                    .fold((d.x, d.x + d.w), |(a, b), t| (a.min(t.x), b.max(t.x + t.w)));
                let bounds = Rect::from_xywh(0.0, from, rail_w, to - from);
                Some(push_span_gap(session, bounds, (d.x, d.x + d.w), true)?)
            }
            None => None,
        };
        for tab in tabs
            .iter()
            .filter(|t| !t.dragging)
            .chain(tabs.iter().filter(|t| t.dragging))
        {
            if tab.dragging
                && let Some(brush) = under_drag.take()
            {
                pop_strip_fade(session, brush);
            }
            let ta = tab.alpha.clamp(0.0, 1.0);
            if ta <= 0.0 {
                continue;
            }
            let rect = row(tab.x, tab.w);
            let radius = header_control_radius(theme, rect);
            // How selected the row looks, and how much of that its own fill shows (none while
            // the pill glides). Press and hover feedback take the rest: on every row of a
            // collapsed column, the shown tab's included.
            let sel = rail_selected(tab.active, tab.dragging, expanded);
            let own = if pill.is_none() { sel } else { 0.0 };
            if own > 0.0 {
                selected(rect, ta * own)?;
            }
            if tab.pressed && own < 1.0 {
                let a = ta * (1.0 - own);
                let fill = session.create_solid_brush(with_alpha(theme.subtle_pressed, a))?;
                session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &fill);
            } else if tab.hover > 0.0 && sel < 1.0 {
                let a = tab.hover * ta * (1.0 - sel);
                let fill = session.create_solid_brush(with_alpha(theme.subtle_hover, a))?;
                session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &fill);
            }
            if tab.drop_target > 0.0 {
                let a = tab.drop_target.min(1.0) * ta;
                let fill = session.create_solid_brush(with_alpha(theme.selection_fill, a))?;
                session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &fill);
                let ring = session.create_solid_brush(with_alpha(theme.selection_stroke, a))?;
                session.draw_rounded_rect(&px.ring(rect, radius), &ring, px.hair());
            }
            if let Some(color) = tab.color {
                let dot = Rect::from_xywh(
                    rect.left + 10.0,
                    rect.top + rect.height() * 0.5 - 3.0,
                    6.0,
                    6.0,
                );
                let brush = session.create_solid_brush(with_alpha(color, ta))?;
                session.fill_rounded_rect(&RoundedRect::uniform(dot, 3.0), &brush);
            }
            let shown_on = lens_opacity(theme, opacity, tab.active);
            let foreground =
                header_foreground(backdrop, theme, tab.key, rect, scale, shown_on, tint);
            let color = if tab.pressed && !tab.dragging {
                foreground.text_secondary
            } else {
                tab.title_color
                    .unwrap_or_else(|| foreground.title_ink(foreground.text_primary))
            };
            // A navigated portal's up button ends the shown tab's row (its room stays while the
            // fence collapses, so the caption does not re-fit at the end).
            let up = tab.active && deco.up_button;
            let room = self.rail_title_room(rail_w, colored, (folders, desktops), tab.badge, up);
            let caption = Rect::from_xywh(rect.left + text_left, rect.top, room, rect.height());
            let glyph = |glyph: &str, x: f32, brush: &Brush| {
                let slot = Rect::from_xywh(x, rect.top, TAB_ICON_W, rect.height());
                let format = &self.title_glyph_format;
                self.draw_glyph(session, &foreground, glyph, format, &slot, brush, ta);
            };
            if tab.folder_icon {
                let brush = session.create_solid_brush(with_alpha(color, ta))?;
                glyph(
                    "\u{E8B7}",
                    caption.left - tab_icon_w(desktops) - TAB_ICON_W - 2.0,
                    &brush,
                );
            }
            if tab.desktop_icon {
                let brush = session.create_solid_brush(with_alpha(color, ta))?;
                glyph(DESKTOP_GLYPH, caption.left - TAB_ICON_W - 2.0, &brush);
            }
            // The shown tab's semibold caption cross-fades to the others' regular weight as the
            // fence collapses to the column.
            // After its folder changed the shown tab's caption fades in, as in the title row.
            let ca = if tab.active {
                ta * (1.0 - state.swap.clamp(0.0, 1.0))
            } else {
                ta
            };
            for (strong, a) in [(true, sel), (false, 1.0 - sel)] {
                let a = a * ca;
                if a <= 0.0 {
                    continue;
                }
                let brush = session.create_solid_brush(with_alpha(color, a))?;
                let fx = text_edge(&foreground, color, a, false);
                let fmt = &self.rail_title_format(tab.title_size, strong);
                let fitted = crate::text::fit_width(tab.title, fmt, room);
                self.draw_caption(session, &fitted, fmt, &caption, &brush, fx);
            }
            // Like the selection fill, the up button is gone from a collapsed column.
            let up_a = ta * expanded;
            if up && up_a > 0.0 {
                // Up (Segoe Fluent E74A): SubtleFill on hover, SubtleFillColorTertiary while
                // pressed, as in the title row.
                let box_r = TitleDeco::rail_up_box(rect);
                let fill = if state.up_pressed {
                    Some(with_alpha(theme.subtle_pressed, up_a))
                } else if state.up_hover > 0.0 {
                    Some(with_alpha(theme.subtle_hover, state.up_hover * up_a))
                } else {
                    None
                };
                if let Some(fill) = fill {
                    let brush = session.create_solid_brush(fill)?;
                    session.fill_rounded_rect(&RoundedRect::uniform(box_r, 4.0), &brush);
                }
                let glyph = session.create_solid_brush(with_alpha(
                    if state.up_pressed {
                        foreground.text_tertiary
                    } else {
                        foreground.text_secondary
                    },
                    up_a,
                ))?;
                let format = &self.glyph_format;
                self.draw_glyph(
                    session,
                    &foreground,
                    "\u{E74A}",
                    format,
                    &box_r,
                    &glyph,
                    up_a,
                );
            }
            if let Some(badge) = tab.badge {
                let badge_w = self.tab_badge_width(badge) - TAB_BADGE_GAP;
                let up_w = if up { 26.0 } else { 0.0 };
                let r = Rect::from_xywh(
                    rect.right - 8.0 - badge_w - up_w,
                    rect.top + ((rect.height() - TAB_BADGE_H) * 0.5).round(),
                    badge_w,
                    TAB_BADGE_H,
                );
                let fill = session.create_solid_brush(with_alpha(theme.accent, ta))?;
                session.fill_rounded_rect(&RoundedRect::uniform(r, TAB_BADGE_H * 0.5), &fill);
                // TextOnAccentFillColorPrimary, as on the title-row pills.
                let on_accent = if dark {
                    ColorF::from_rgba8(0, 0, 0, 0xFF)
                } else {
                    ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF)
                };
                let text = session.create_solid_brush(with_alpha(on_accent, ta))?;
                session.draw_text(badge, &self.badge_format, &r, &text);
            }
        }
        if let Some(brush) = under_drag.take() {
            pop_strip_fade(session, brush);
        }
        if let Some(brush) = rail_fade {
            pop_strip_fade(session, brush);
        }
        Ok(())
    }

    /// Draws the List / Details rows into a content surface of `width` x `height` DIPs. The
    /// header (if any) is fixed at the top; `rows` are already offset by the scroll position
    /// and positioned below the header.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_rows<'a>(
        &self,
        session: &DrawingSession<'_>,
        clip: Option<&Clip<'_>>,
        theme: &Theme,
        scale: f32,
        bitmaps: &mut BitmapCache,
        width: f32,
        height: f32,
        rows: &'a RowsDraw<'a>,
    ) -> Result<()> {
        session.clear(ColorF::TRANSPARENT);
        let px = Px::new(scale);
        let state = StateBrushes::new(session, theme)?;
        draw_drop_wash(session, theme, &state, width, height, rows.drop_highlight);
        let selected = session.create_solid_brush(theme.selection_fill)?;
        let selected_stroke = session.create_solid_brush(theme.selection_stroke)?;
        let cols = rows.columns;
        let header_h = rows.header_h;
        let fonts = self.label_font.borrow();
        let (row_format, row_format_right) = (&fonts.row, &fonts.row_right);
        let below = Some(1.0 / scale.max(1.0));
        let paint_text = |text: &str, format: &TextFormat, rect: Rect, muted: bool, alpha: f32| {
            let color = if muted {
                theme.text_secondary
            } else {
                theme.text_primary
            };
            let brush = state.a(with_alpha(color, alpha));
            let mut edge = text_edge(theme, color, alpha, true);
            if let Some(shadow) = &mut edge.shadow {
                shadow.moving = rows.gliding;
            }
            self.draw_row_text(session, text, format, &rect, brush, edge, below);
        };
        // Dates, types, sizes and the column captions end in an ellipsis when their column is
        // too narrow, as in Explorer, and stay clipped to it so they never run into the next.
        let paint_clipped =
            |text: &str, format: &TextFormat, rect: Rect, alpha: f32| -> Result<()> {
                let fitted = self.fit_width(text, format, rect.width());
                let paint = || {
                    paint_text(&fitted, format, rect, true, alpha);
                    Ok(())
                };
                match clip {
                    Some(clip) => clip.scoped(&rect, paint),
                    None => paint(),
                }
            };

        // A row's texts: the name, then its columns, which are clipped.
        let texts_of = |row: &'a RowCell<'a>| {
            let text_x = cols.name_x + rows.icon_size + 8.0;
            let name_w = (cols.name_x + cols.name_w - text_x).max(0.0);
            let place = |x, w| Rect::from_xywh(x, row.y, w, row.h);
            let column =
                |text, format, at: Option<(f32, f32)>| at.map(|(x, w)| (text, format, place(x, w)));
            let columns = [
                column(row.date, row_format, cols.date),
                column(row.type_name, row_format, cols.type_),
                column(row.size, row_format_right, cols.size),
            ];
            ((row.name, row_format, place(text_x, name_w)), columns)
        };
        if let Some(mut shadow) = text_edge(theme, theme.text_primary, 1.0, true).shadow {
            shadow.moving = rows.gliding;
            let in_view = (rows.rows.iter())
                .filter(|r| r.y + r.h > header_h && r.y <= height)
                .flat_map(|r| {
                    let ((name, format, rect), columns) = texts_of(r);
                    let columns = (columns.into_iter().flatten())
                        .map(|(t, f, r)| (Cow::Owned(self.fit_width(t, f, r.width())), f, r));
                    std::iter::once((Cow::Borrowed(name), format, rect)).chain(columns)
                });
            self.prepare_shadows(session, shadow, in_view);
        }

        let mut paint_rows = || -> Result<()> {
            // Section headers scroll with the rows, under the fixed column header. The caption
            // starts where the 名称 caption does; the hairline runs from its end to the margin.
            if !rows.group_headers.is_empty() {
                let line = session.create_solid_brush(theme.hairline())?;
                let text_x = cols.name_x;
                let right = width - 8.0;
                for h in rows.group_headers {
                    if h.y + h.h <= header_h || h.y > height {
                        continue;
                    }
                    let text_w = crate::text::measure_width(h.text, &self.group_format)
                        .min((right - text_x).max(1.0))
                        .max(1.0);
                    paint_text(
                        h.text,
                        &self.group_format,
                        Rect::from_xywh(text_x, h.y, text_w, h.h),
                        true,
                        1.0,
                    );
                    draw_group_rule(session, px, h, text_x + text_w, right, &line);
                }
            }
            for row in rows.rows {
                if row.y + row.h <= header_h || row.y > height {
                    continue;
                }
                let alpha = row.alpha.clamp(0.0, 1.0);
                if alpha <= 0.0 {
                    continue;
                }
                let mut rect =
                    Rect::from_xywh(4.0, row.y + 1.0, (width - 8.0).max(0.0), row.h - 2.0);
                rect.right = rect.right.min(rows.plates_right).max(rect.left);
                if alpha >= 1.0 {
                    draw_item_state(
                        session,
                        theme,
                        &state,
                        px,
                        rect,
                        row.hover,
                        row.selection,
                        rows.selection_inactive,
                        row.pressed,
                        row.focused,
                        row.drop_target,
                    );
                }
                let icon_x = cols.name_x;
                let icon_y = row.y + (row.h - rows.icon_size) / 2.0;
                draw_item_icon(
                    session,
                    theme,
                    &state,
                    bitmaps,
                    row.icon_key,
                    row.icon,
                    row.failed,
                    row.dimmed,
                    alpha,
                    row.icon_alpha,
                    icon_x,
                    icon_y,
                    rows.icon_size,
                    3.0,
                    row.cloud,
                    px,
                )?;
                let ((name, format, rect), columns) = texts_of(row);
                paint_text(name, format, rect, row.dimmed, alpha);
                for (text, format, rect) in columns.into_iter().flatten() {
                    paint_clipped(text, format, rect, alpha)?;
                }
            }
            Ok(())
        };
        let bottom = rows.rows_bottom.min(height);
        match clip {
            Some(clip) if header_h > 0.0 || bottom < height => {
                // A row scrolled partly under the fixed header must not paint through its
                // captions. The header has no opaque fill (the surface is transparent over the
                // backdrop), so clip the rows to the band below it instead (and above the
                // empty height under the whole rows).
                clip.scoped(
                    &Rect::from_xywh(0.0, header_h, width, (bottom - header_h).max(0.0)),
                    paint_rows,
                )?;
            }
            _ => paint_rows()?,
        }

        // Fixed header over the rows (Details only): column captions (all secondary, like
        // Explorer's header), a full-width hairline underneath and the sort chevron centred at
        // the top of the sorted column.
        if header_h > 0.0 {
            let line = session.create_solid_brush(theme.hairline())?;
            let hair = px.hair();
            // Column dividers (grab handles for resizing) in the gutter left of each column.
            for col in [cols.date, cols.type_, cols.size].into_iter().flatten() {
                let (y0, y1) = (px.snap(6.0), px.snap(header_h - 6.0));
                session.fill_rect(
                    &Rect::from_xywh(px.snap(col.0 - 4.5), y0, hair, (y1 - y0).max(0.0)),
                    &line,
                );
            }
            session.fill_rect(
                &Rect::from_xywh(0.0, px.snap(header_h) - hair, width, hair),
                &line,
            );
            let mut captions: Vec<(f32, f32, &str, HeaderColumn, bool)> = Vec::new();
            captions.push((
                cols.name_x,
                cols.name_w,
                pecofence_core::i18n::text("名称"),
                HeaderColumn::Name,
                false,
            ));
            if let Some((x, w)) = cols.date {
                captions.push((
                    x,
                    w,
                    pecofence_core::i18n::text("修改日期"),
                    HeaderColumn::Date,
                    false,
                ));
            }
            if let Some((x, w)) = cols.type_ {
                captions.push((
                    x,
                    w,
                    pecofence_core::i18n::text("类型"),
                    HeaderColumn::Type,
                    false,
                ));
            }
            if let Some((x, w)) = cols.size {
                captions.push((
                    x,
                    w,
                    pecofence_core::i18n::text("大小"),
                    HeaderColumn::Size,
                    true,
                ));
            }
            for (x, w, text, col, right) in captions {
                // The 名称 cell still starts 8 DIPs from the edge, where its hit area does
                // (`DetailColumns::column_at`): only its caption moved to the title's edge.
                let left = if col == HeaderColumn::Name {
                    x - 8.0
                } else {
                    x - 4.0
                };
                let cell_rect = Rect::from_xywh(left, 2.0, x + w + 4.0 - left, header_h - 6.0);
                let cell = RoundedRect::uniform(cell_rect, header_control_radius(theme, cell_rect));
                let hover = rows
                    .header_hover
                    .iter()
                    .find(|(c, _)| *c == col)
                    .map_or(0.0, |(_, a)| *a);
                if rows.header_pressed == Some(col) {
                    let b = session.create_solid_brush(theme.subtle_pressed)?;
                    session.fill_rounded_rect(&cell, &b);
                } else if hover > 0.0 {
                    let b = session.create_solid_brush(with_alpha(theme.subtle_hover, hover))?;
                    session.fill_rounded_rect(&cell, &b);
                }
                let fmt = if right { row_format_right } else { row_format };
                paint_clipped(text, fmt, Rect::from_xywh(x, 0.0, w, header_h - 1.0), 1.0)?;
                if rows.sort_column == Some(col) {
                    // 8 px chevron flush with the header top, horizontally centred in the cell
                    // (the Win32 header control's sort arrow), same grey as the captions.
                    let glyph = if rows.sort_descending {
                        "\u{E70D}"
                    } else {
                        "\u{E70E}"
                    };
                    paint_text(
                        glyph,
                        &self.sort_glyph_format,
                        Rect::from_xywh(x + (w - 12.0) / 2.0, 0.0, 12.0, 10.0),
                        true,
                        1.0,
                    );
                }
            }
        }

        if let Some(m) = rows.marquee
            && m.right > m.left
            && m.bottom > m.top
        {
            let m = Rect {
                left: m.left.round(),
                top: m.top.round().max(header_h),
                right: m.right.round(),
                bottom: m.bottom.round(),
            };
            if m.bottom > m.top {
                session.fill_rounded_rect(&RoundedRect::uniform(m, 4.0), &selected);
                session.draw_rounded_rect(&px.ring(m, 4.0), &selected_stroke, px.hair());
            }
        }

        if let Some(r) = rows.insert_caret {
            draw_insert_caret(session, theme, &state, r, header_h, rows.insert_caret_alpha);
        }

        if let Some(bar) = rows.scrollbar {
            draw_scrollbar(session, theme, &self.sort_glyph_format, width, bar)?;
        }

        if let Some((text, alpha)) = rows.empty_text {
            let faded = session.create_solid_brush(with_alpha(theme.text_secondary, alpha))?;
            let avail = (height - header_h).max(0.0);
            let placed_by = rows
                .empty_text_height
                .map_or(avail, |h| (h - header_h).max(0.0));
            let y0 = empty_text_top(placed_by);
            let (x, w) = balanced_wrap_span(text, &self.empty_format, width);
            self.draw_caption(
                session,
                text,
                &self.empty_format,
                &Rect::from_xywh(x, header_h + y0, w, (avail - y0).max(0.0)),
                &faded,
                text_edge(theme, theme.text_secondary, alpha, false),
            );
            if alpha >= 1.0
                && let Some(action) = rows.empty_action
                && let Some(rect) =
                    self.empty_action_rect(text, action.label, width, height, header_h)
            {
                self.draw_empty_action(session, theme, &rect, &action)?;
            }
        }
        Ok(())
    }

    /// Draws the item grid into a content surface of `width` x `height` DIPs (origin 0,0).
    /// `clip` cuts the items off at `content.items_bottom`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_content(
        &self,
        session: &DrawingSession<'_>,
        clip: Option<&Clip<'_>>,
        theme: &Theme,
        scale: f32,
        bitmaps: &mut BitmapCache,
        width: f32,
        height: f32,
        content: &ContentDraw<'_>,
    ) -> Result<()> {
        session.clear(ColorF::TRANSPARENT);
        let px = Px::new(scale);
        let state = StateBrushes::new(session, theme)?;
        draw_drop_wash(
            session,
            theme,
            &state,
            width,
            height,
            content.drop_highlight,
        );

        let selected = session.create_solid_brush(theme.selection_fill)?;
        let selected_stroke = session.create_solid_brush(theme.selection_stroke)?;
        let label = session.create_solid_brush(theme.text_primary)?;
        let label_dim = session.create_solid_brush(theme.text_secondary)?;
        if let Ok(mut names) = self.name_pictures.try_borrow_mut() {
            names.next_frame();
        }

        let mut paint_items = || -> Result<()> {
            // "按时间分组" section headers: secondary caption at the title's left edge, then an
            // Explorer-style hairline to the right margin. Static bands (the items glide), painted
            // first so an unfolded label may overdraw them like it overdraws the row below.
            if !content.group_headers.is_empty() {
                let line = session.create_solid_brush(theme.hairline())?;
                let below = Some(1.0 / scale.max(1.0));
                let text_x = TEXT_LEFT;
                let right = width - 8.0;
                for h in content.group_headers {
                    if h.y + h.h <= 0.0 || h.y > height {
                        continue;
                    }
                    let text_w = crate::text::measure_width(h.text, &self.group_format)
                        .min((right - text_x).max(1.0))
                        .max(1.0);
                    let rect = Rect::from_xywh(text_x, h.y, text_w, h.h);
                    let edge = text_edge(theme, theme.text_secondary, 1.0, true);
                    self.draw_row_text(
                        session,
                        h.text,
                        &self.group_format,
                        &rect,
                        &label_dim,
                        edge,
                        below,
                    );
                    draw_group_rule(session, px, h, text_x + text_w, right, &line);
                }
            }

            // The cell whose label unfolds is painted after every other cell: like the desktop's
            // focused icon it overdraws the row below.
            self.prepare_name_shadows(session, theme, content, height);
            let mut deferred: Option<&ItemCell<'_>> = None;
            let mut waiting: Vec<&ItemCell<'_>> = Vec::new();
            for cell in content.items {
                if cell.y + cell.h < 0.0 || cell.y > height {
                    continue;
                }
                if cell.full_label.is_some() && deferred.is_none() {
                    deferred = Some(cell);
                    continue;
                }
                if self.draw_cell(
                    session, theme, bitmaps, &state, px, content, cell, &label, &label_dim, None,
                    true,
                )? {
                    waiting.push(cell);
                }
            }
            // The names without a picture yet: the pictures are made together, then each name
            // is drawn (from its picture, or as text when it got none).
            if !waiting.is_empty() {
                if let (Ok(mut names), Ok(mut shadows)) = (
                    self.name_pictures.try_borrow_mut(),
                    self.text_shadows.try_borrow_mut(),
                ) {
                    names.make(session, &mut shadows);
                }
                for cell in waiting {
                    self.draw_cell_name(
                        session, theme, &state, content, cell, &label, &label_dim, None, false,
                    );
                }
            }
            if let Some(cell) = deferred {
                // The caller measured the unfolded text when it fitted it (`fit_lines_counted`):
                // no second layout per frame here.
                let unfold = cell.full_label.map(|(text, lines)| (text, lines.max(1)));
                self.draw_cell(
                    session, theme, bitmaps, &state, px, content, cell, &label, &label_dim, unfold,
                    false,
                )?;
            }
            Ok(())
        };
        match clip {
            Some(clip) if content.items_bottom < height => clip.scoped(
                &Rect::from_xywh(0.0, 0.0, width, content.items_bottom.max(0.0)),
                paint_items,
            )?,
            _ => paint_items()?,
        }

        if let Some(m) = content.marquee
            && m.right > m.left
            && m.bottom > m.top
        {
            // Plan §6.2: marqueeFill with a 4 px corner radius plus the selection stroke,
            // snapped to whole DIPs so the 1 px stroke stays crisp.
            let m = Rect {
                left: m.left.round(),
                top: m.top.round(),
                right: m.right.round(),
                bottom: m.bottom.round(),
            };
            session.fill_rounded_rect(&RoundedRect::uniform(m, 4.0), &selected);
            session.draw_rounded_rect(&px.ring(m, 4.0), &selected_stroke, px.hair());
        }

        if let Some(r) = content.insert_caret {
            draw_insert_caret(
                session,
                theme,
                &state,
                r,
                f32::MIN,
                content.insert_caret_alpha,
            );
        }

        if let Some(bar) = content.scrollbar {
            draw_scrollbar(session, theme, &self.sort_glyph_format, width, bar)?;
        }

        if let Some((text, alpha)) = content.empty_text {
            let secondary = session.create_solid_brush(with_alpha(theme.text_secondary, alpha))?;
            let y0 = empty_text_top(content.empty_text_height.unwrap_or(height));
            let (x, w) = balanced_wrap_span(text, &self.empty_format, width);
            self.draw_caption(
                session,
                text,
                &self.empty_format,
                &Rect::from_xywh(x, y0, w, (height - y0).max(0.0)),
                &secondary,
                text_edge(theme, theme.text_secondary, alpha, false),
            );
            if alpha >= 1.0
                && let Some(action) = content.empty_action
                && let Some(rect) = self.empty_action_rect(text, action.label, width, height, 0.0)
            {
                self.draw_empty_action(session, theme, &rect, &action)?;
            }
        }
        if let Some(mark) = &content.corner_mark {
            // On the bare wallpaper, whatever its colours: a dark capsule with white text, a
            // little denser under the pointer.
            let plate = if mark.hover { 0.72 } else { 0.5 };
            session.fill_rounded_rect(
                &RoundedRect::uniform(mark.rect, CORNER_MARK_H / 2.0),
                &session.create_solid_brush(ColorF {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: plate,
                })?,
            );
            session.draw_text(
                mark.text,
                &self.badge_format,
                &mark.rect,
                &session.create_solid_brush(ColorF {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                })?,
            );
        }
        Ok(())
    }

    /// Width and height (DIPs) of a corner mark that reads `text`.
    pub fn corner_mark_size(&self, text: &str) -> (f32, f32) {
        (
            (crate::text::measure_width(text, &self.badge_format) + 2.0 * CORNER_MARK_PAD).ceil(),
            CORNER_MARK_H,
        )
    }
}

/// One line of a note fence (便签与待办) as drawn: its text and, for a to-do, whether it is
/// ticked.
pub struct NoteLineDraw<'a> {
    pub text: &'a str,
    pub todo: Option<bool>,
}

/// What a note shows on top of its text while it is being edited: the caret (the line and
/// the place in that line's drawn text, in UTF-16 units; None while it is blinked off) and
/// the selected part of each line (the line, from, to, and whether the selection goes on
/// past the line's end).
pub struct NoteEditDraw<'a> {
    pub caret: Option<(usize, usize)>,
    pub selection: &'a [(usize, usize, usize, bool)],
}

/// What [`FenceChrome::draw_note`] drew that takes the pointer, in surface DIPs: each to-do's
/// line index with its check box, and each web address (its line and its start in the line's
/// text, UTF-16 units) with one box per line on screen it runs over.
#[derive(Default)]
pub struct NoteDrawn {
    pub boxes: Vec<(usize, Rect)>,
    pub links: Vec<(usize, usize, Rect)>,
}

/// What a note shows while one of its to-dos is moved by a drag: how far below its place
/// each line is drawn (DIPs: the lines that make room glide, the dragged one follows the
/// pointer), and the lifted line with how much of its plate shows (0 to 1). The lifted line
/// is drawn above the others on the plate a script fence's row has under the pointer, and
/// what it passes over is not drawn under it, as with a dragged tab.
pub struct NoteDragDraw<'a> {
    pub offsets: &'a [f32],
    pub lifted: Option<(usize, f32)>,
}

/// One line of a note laid out: its wrapped text, where the text starts, its top from the
/// first line's top (before any scrolling) and its height. `inked`: the draw before put a
/// link's ink (and underline) on the layout; the rows are kept from one draw to the next, so
/// that comes off before the row is drawn again.
struct NoteRow {
    layout: TextLayout,
    x: f32,
    y: f32,
    h: f32,
    inked: Cell<bool>,
}

/// The text of a note measured for scrolling: the top of every line of
/// text as wrapped (from the first one's top; the content rests on one of them), how far
/// one line of the wheel goes, and the height the content scrolls over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolTextExtent {
    pub tops: Vec<f32>,
    pub line_step: f32,
    pub height: f32,
}

/// Note layout in surface DIPs: the text inset from the left and right edges and from the top.
pub const NOTE_PAD_X: f32 = TEXT_LEFT;
pub const NOTE_PAD_TOP: f32 = 2.0;
/// Edge of a to-do check box and the gap after it (at the normal text size).
pub const NOTE_BOX: f32 = 16.0;
const NOTE_BOX_GAP: f32 = 8.0;
/// Extra space between two lines of a note (at the normal text size).
const NOTE_LINE_GAP: f32 = 6.0;
/// 文字大小 of note and script fences: 小, 标准, 大, 特大 (0 to 3) in DIPs. 标准 is the Body 14
/// the notes always had.
pub const TOOL_TEXT_SIZES: [f32; 4] = [12.0, 14.0, 18.0, 24.0];
/// Check mark in Segoe Fluent Icons / Segoe MDL2 Assets.
const CHECK_GLYPH: &str = "\u{E73E}";
/// "Open in new window" in Segoe Fluent Icons / Segoe MDL2 Assets: a script row that opens
/// something, on hover.
const OPEN_GLYPH: &str = "\u{E8A7}";
/// A script row's hover plate reaches this far past its text.
const SCRIPT_ROW_PAD_X: f32 = 6.0;
const SCRIPT_ROW_PAD_Y: f32 = 3.0;
/// Two top-level rows of which at least one is a control (a box, one of HTML's inputs, a
/// button, a container) stand the default spacing apart: this much more than rows of text,
/// which keep their 6 (a list keeps its pitch, a fence sized to its rows does not start to
/// scroll). Two rows that are each a ticked or unticked line (a plugin's to-do rows, rows of
/// check boxes) touch: each is as tall as a control, a list's pitch of 32.
const SCRIPT_CONTROL_GAP: f32 = look::SPACING_DEFAULT - 2.0 * SCRIPT_ROW_PAD_Y;
/// Height a `---` separator takes, its line in the middle (at the normal text size).
const SCRIPT_SEPARATOR_H: f32 = 11.0;
/// Room for the arrow of a row that opens something (at the normal text size).
const SCRIPT_ARROW_W: f32 = 18.0;
/// A button of a row of cells: its plate reaches this far past its glyph, and the next cell
/// starts this far past the plate.
const SCRIPT_CELL_PAD_X: f32 = 7.0;
const SCRIPT_CELL_GAP: f32 = 2.0;
/// A slider is never narrower than this.
const SCRIPT_SLIDER_MIN_W: f32 = 48.0;
/// A slider's thumb is `2 * SCRIPT_SLIDER_INSET` DIPs wide; its position 0 and 1 are this far
/// from the ends of the slider's area, which is where a click turns into a position.
pub const SCRIPT_SLIDER_INSET: f32 = controls::THUMB_R;
const SCRIPT_SLIDER_TRACK_H: f32 = look::SLIDER_TRACK_THEME_HEIGHT;
/// 时钟与日期 in a new clock (240 × 140 DIPs, so 104 DIPs under its title row): the time and
/// date sizes in DIPs. A clock of another size scales them (`FenceChrome::clock_text_sizes`).
const CLOCK_TIME_DIP: f32 = 40.0;
const CLOCK_DATE_DIP: f32 = 14.0;
const CLOCK_BASE_H: f32 = 104.0;
/// The width a clock's texts are fitted to leaves this much at each side: the side inset
/// the texts had before they moved to the fence's one left edge (`NOTE_PAD_X`), so a clock
/// whose width sets its size keeps the size it had.
const CLOCK_FIT_PAD_X: f32 = 14.0;
/// How far the clock's text shrinks and grows from the sizes above.
const CLOCK_SCALE_MIN: f32 = 0.6;
const CLOCK_SCALE_MAX: f32 = 4.0;
/// The smallest date text: under it the date is hard to read.
const CLOCK_DATE_MIN_DIP: f32 = 11.0;

/// One row of a script fence (脚本栅栏) to draw.
pub struct ScriptRowDraw<'a> {
    pub text: &'a str,
    pub separator: bool,
    pub todo: Option<bool>,
    pub color: Option<ColorF>,
    pub icon: Option<&'a str>,
    /// A click does something: a hover plate.
    pub clickable: bool,
    /// A click opens a URL or file: an arrow on hover.
    pub opens: bool,
    /// The text's size over the fence's 文字大小 (a plugin row's `size`), and bold.
    pub size: f32,
    pub bold: bool,
    /// A row of cells side by side (a `::` line); the other fields are not used then.
    pub cells: &'a [ScriptCellDraw<'a>],
    /// A picture in place of text (an `image=` row).
    pub image: Option<ScriptImageDraw<'a>>,
    /// `hidden=true`: not drawn, no room taken.
    pub hidden: bool,
    /// A plugin row's parts: `fit` (its short text; the text is sized with the fence as the
    /// clock's time), pieces of one line, the text blurred until the pointer is on it, a bar
    /// under the text (0 to 1), a chart, a drawing with its pictures by step, a text box (its
    /// value, its placeholder and how many lines tall it is), and `hover`: the row reports the
    /// pointer (its tip, its blur, its menu) also when a click does nothing.
    pub fit: Option<&'a str>,
    pub spans: &'a [Span],
    pub blur: bool,
    pub progress: Option<f32>,
    pub chart: Option<&'a Chart>,
    pub canvas: Option<(&'a Canvas, &'a [Option<ScriptImageDraw<'a>>])>,
    pub line: Option<(&'a str, &'a str, usize)>,
    /// The box (`line`) is a drop-down: a chevron stands at its right end.
    pub dropdown: bool,
    /// The box (`line`) is a date: a calendar glyph stands at its right end, as on WinUI's
    /// CalendarDatePicker.
    pub calendar: bool,
    /// The box (`line`) is a time of day: a clock glyph stands at its right end, in the
    /// date's place and size.
    pub clock: bool,
    /// The box (`line`) cannot be typed in (HTML's `readOnly`): a fainter plate.
    pub read_only: bool,
    /// The box (`line`) is typed in on the fence itself: its selection, composition and caret.
    pub edit: Option<EditDraw>,
    /// A row that is dragged among its siblings would go here: a line at this row's top
    /// (false) or bottom (true).
    pub insert: Option<bool>,
    /// A container that scrolls by itself: how far its content is to be moved to the left and
    /// up, and whether it stays at its end (a row in it is followed and it stood at its end).
    pub scroll: Option<([f32; 2], bool)>,
    pub hover: bool,
    /// A row inside a container (a plugin row with `children`): its container's place in the
    /// rows. A container's rows follow it. `key`: of a top-level container, a number that
    /// changes with what places its boxes. `style`: the row's CSS style.
    pub parent: Option<usize>,
    pub container: bool,
    pub key: u64,
    pub style: Option<&'a pecofence_plugin_host::view::Style>,
    /// A to-do row of a plugin: with today's sizes it is as tall as a control, its box and
    /// text in the middle, and touches the next such row (a script fence's to-do rows keep
    /// their distances). Every to-do row answers the pointer with its box, as a check box,
    /// and has no plate behind it.
    pub check: bool,
}

impl ScriptRowDraw<'_> {
    /// How wide the column of the glyph at the right end of the row's box is: a drop-down's
    /// chevron, a date's calendar, a time's clock.
    fn glyph_column(&self) -> Option<f32> {
        match (self.dropdown, self.calendar || self.clock) {
            // A box that cannot be opened has no glyph that says it can.
            _ if self.read_only => None,
            (true, _) => Some(look::COMBO_BOX_DROP_DOWN_COLUMN_WIDTH),
            (false, true) => Some(look::CALENDAR_DATE_PICKER_GLYPH_COLUMN_WIDTH),
            _ => None,
        }
    }
}

/// The picture of an `image=` row: its decoded pixels, their cache key and the height (DIPs) it
/// is drawn at most.
pub struct ScriptImageDraw<'a> {
    pub key: &'a str,
    pub image: &'a crate::backdrop::Image,
    pub height: f32,
}

/// One cell of a row of cells: a button (clickable), a slider (`slider` is its position, 0 to
/// 1) or text.
pub struct ScriptCellDraw<'a> {
    pub text: &'a str,
    pub color: Option<ColorF>,
    pub clickable: bool,
    pub slider: Option<f32>,
    /// A fixed width in DIPs at the normal text size, and where the text sits in it (0 left,
    /// 0.5 centre, 1 right).
    pub width: Option<f32>,
    pub align: f32,
    /// A button that is on: its plate stays filled with the accent colour.
    pub checked: bool,
    /// Drawn in bold.
    pub bold: bool,
    /// A check box before the text, ticked or not.
    pub checkbox: Option<bool>,
    /// The space after the cell in DIPs at the normal text size; None: the usual one.
    pub gap: Option<f32>,
    /// A picture in the cell (`image=`), drawn as tall as `height` DIPs at most and as wide as
    /// the cell's `width` (its own ratio when there is none); the row takes the tallest one.
    pub image: Option<ScriptImageDraw<'a>>,
    /// `fill=true`: the cell takes the width the others leave (as a slider does), so the cells
    /// after it stay against the right edge; its text ends with an ellipsis where it does not fit.
    pub fill: bool,
    /// `under=true`: the cell goes under the one before it, in the same column.
    pub under: bool,
    /// A plugin cell's text is blurred until the pointer is on it.
    pub blur: bool,
    /// The cell reports the pointer (its look under it, the wheel) also when a click does nothing.
    pub hover: bool,
    /// What the box before the text is (with `checkbox`).
    pub mark: CellMark,
    /// A button with a plate of its own (HTML's input of type `button` or `submit`).
    pub button: Option<ButtonKind>,
    /// The least height of the cell's line in DIPs at the normal text size: a cell that
    /// stands for one of HTML's inputs is as tall as a control ([`CONTROL_H`]). 0: none.
    pub line: f32,
    /// A button's own corner radius (its style's `borderRadius`; None: the look's), and the
    /// size of the icon of a button that is an icon alone (its style's `fontSize`; 0: 16).
    pub radius: Option<f32>,
    pub glyph: f32,
    /// What a cell that takes a click looks like when nothing else shapes it.
    pub shape: CellShape,
}

/// What a button looks like: the standard one, the accent one (HTML's `submit`, a view's one
/// main action) or a quiet one, which has no plate at rest (a tool button; a `button` whose
/// style says `backgroundColor: "transparent"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Standard,
    Accent,
    Quiet,
}

/// The shape of a cell that takes a click and has no look of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellShape {
    /// Nothing at rest, the row's plate under the pointer: a list's entry, a cell in a
    /// clickable row, a cell with a colour of its own, every cell of a script fence.
    #[default]
    Plain,
    /// A plugin's command that stands for itself (暂停, Copy): a quiet button's plate at
    /// rest, inside the cell's bounds.
    Command,
    /// A plugin's cell of one glyph or sign: nothing at rest, a small square under the
    /// pointer and held.
    Glyph,
}

/// The box before a cell's text: a check box, a radio button (round, a dot when it is chosen),
/// the swatch of a colour, or a switch (`disabled`: it takes no click).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum CellMark {
    #[default]
    Check,
    Radio,
    Swatch(ColorF),
    Switch {
        disabled: bool,
    },
}

/// How far a plugin's blurred text is blurred (the Gaussian's deviation, DIPs).
const PLUGIN_BLUR_DIP: f32 = 4.0;

/// A plugin's colour (a name in the shade for `theme`'s plate, `#rrggbb`, or a form with
/// alpha: `pecofence_core::script_output::plugin_rgba`).
fn plugin_color(theme: &Theme, color: Option<&str>) -> Option<ColorF> {
    let dark = theme.text_primary.r > 0.5;
    // Grey is the theme's secondary text, which keeps its contrast on the plate.
    if matches!(color?.trim().to_ascii_lowercase().as_str(), "gray" | "grey") {
        return Some(theme.text_secondary);
    }
    let [r, g, b, a] = pecofence_core::script_output::plugin_rgba(color?, dark)?;
    Some(ColorF::from_rgba8(r, g, b, a))
}

/// A cell that holds only characters of Unicode's private use area is an icon of the Segoe
/// Fluent Icons font (`\uE768` is Play), drawn in that font and a little larger than the text.
fn is_icon_text(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c))
}

/// A script fence whose rows do not fit scrolls them under the rows it pins. Pinned rows are
/// given up (everything scrolls) when they leave the others less room than this (DIPs).
pub const SCRIPT_PIN_MIN_BAND: f32 = 110.0;

/// The part of a script fence that scrolls, in surface DIPs: where it starts (under the pinned
/// rows), how tall it is, how tall its rows are altogether, and how far they are scrolled.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptBand {
    pub top: f32,
    pub height: f32,
    pub content: f32,
    pub offset: f32,
}

/// How [`FenceChrome::draw_script`] scrolls the rows.
pub struct ScriptScroll<'a> {
    /// The rows before this one stay in place; the others scroll under them (0: all scroll).
    pub pinned_rows: usize,
    /// How far (DIPs) the scrolling rows are moved up.
    pub offset: f32,
    /// The row whose place in the scrolling rows is reported back ([`ScriptDrawn::follow`]).
    pub follow_row: Option<usize>,
    /// The scrollbar to draw over the band, None when there is none (the rows fit, or the bar
    /// is faded out).
    pub bar: &'a dyn Fn(ScriptBand) -> Option<ScrollbarDraw>,
    /// The rows keep the sizes PecoFence 0.5.6 gave them (the view of a plugin that declares
    /// less than 0.5.7): a box's text 6 in and 4 under its top, rows 6 apart also beside a
    /// control. Such a view is no taller than it was and wraps no line earlier.
    pub old_sizes: bool,
    /// How strong the thumbs of the regions that scroll by themselves show (0 to 1): as the
    /// fence's own scrollbar, which is there while the pointer is over the fence.
    pub thumbs: f32,
}

/// What [`FenceChrome::draw_script`] drew.
pub struct ScriptDrawn {
    /// The rows and cells that take the pointer, as painted, and their clips: the pinned rows
    /// in the surface, the others in the band.
    pub painted: Records,
    /// The scrolling part, as drawn.
    pub band: ScriptBand,
    /// A wheel notch and an arrow of the scrollbar move the rows by this much (DIPs): a line.
    pub row_step: f32,
    /// The top and the height of the followed row in the band's rows (the offset not taken
    /// off), None when no row is followed.
    pub follow: Option<(f32, f32)>,
    /// The offsets at which a line of the band's rows is at the band's top, as a note's text
    /// has them: a wheel notch and a thumb let go rest on one, and so does the end.
    pub tops: Vec<f32>,
    /// The regions of a plugin's view that scroll by themselves, as drawn.
    pub regions: Vec<RegionDrawn>,
    /// The lowest edge of the last row in surface DIPs, were nothing scrolled: the height
    /// that shows every row (0: no rows were laid out).
    pub rows_end: f32,
}

/// A region of a plugin's view that scrolls by itself (a container with `overflowY` or
/// `overflowX: "auto"`), as drawn: its row, what shows of it on the surface (inside its
/// border), how far its content is moved to the left and up and how far it can be, its thumbs
/// (at its right edge, and at its bottom edge for sideways; None: all of its content shows
/// that way), and the region it stands in (its place among the regions drawn).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionDrawn {
    pub row: usize,
    pub view: Rect,
    pub offset: [f32; 2],
    pub max: [f32; 2],
    pub thumb: Option<Rect>,
    pub thumb_x: Option<Rect>,
    pub parent: Option<usize>,
}

#[cfg(test)]
impl ScriptDrawn {
    /// The records as the row, the cell (0 for the row itself) and the part of its area that
    /// shows, in painting order.
    fn hits(&self) -> Vec<(usize, usize, Rect)> {
        let part = |i: usize| {
            let p = self.painted.items[i];
            let cell = match p.part {
                Part::Cell(c) => c,
                Part::Piece(c) | Part::Shape(c) => 1 + c,
                Part::Row => 0,
            };
            Some((p.row, cell, self.painted.shown(i)?))
        };
        (0..self.painted.items.len()).filter_map(part).collect()
    }
}

/// Whether a row `h` tall at `y` shows: a pinned row always does, a row of the band when it
/// meets the band (`band_top` to `bottom`).
fn script_row_in_view(in_band: bool, band_top: f32, bottom: f32, y: f32, h: f32) -> bool {
    !in_band || (y + h + SCRIPT_ROW_PAD_Y > band_top && y - SCRIPT_ROW_PAD_Y < bottom)
}

impl FenceChrome {
    /// The text of a note or script fence at 文字大小 `size` (0 to 3, 1 = normal).
    fn tool_text(&self, size: u8) -> &ToolText {
        &self.tool_text[usize::from(size.min(3))]
    }

    /// A note's lines laid out for a content area `width` DIPs wide at 文字大小 `text_size`:
    /// one row per line, wrapped to the width, and the height of one line of text.
    fn note_rows(
        &self,
        width: f32,
        text_size: u8,
        lines: &[NoteLineDraw<'_>],
    ) -> Result<Rc<(Vec<NoteRow>, f32)>> {
        // The same lines at the same width and size: the rows laid out last.
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (width.to_bits(), text_size, lines.len()).hash(&mut h);
            for line in lines {
                (line.text, line.todo.is_some()).hash(&mut h);
            }
            h.finish()
        };
        if let Some((k, rows)) = self.note_rows_cache.borrow().as_ref()
            && *k == key
        {
            return Ok(rows.clone());
        }
        let tt = self.tool_text(text_size);
        let w = (width - 2.0 * NOTE_PAD_X).max(1.0);
        let line_h = TextLayout::new("Ag", &tt.body, w, f32::MAX)?
            .metrics()
            .height;
        let mut rows = Vec::with_capacity(lines.len());
        let mut y = 0.0;
        for line in lines {
            let x = match line.todo {
                Some(_) => NOTE_PAD_X + tt.todo_room(),
                None => NOTE_PAD_X,
            };
            let text_w = (width - x - NOTE_PAD_X).max(1.0);
            // An empty line still takes a line's height.
            let text = if line.text.is_empty() { " " } else { line.text };
            let layout = TextLayout::new(text, &tt.body, text_w, f32::MAX)?;
            let h = layout.metrics().height.max(line_h);
            rows.push(NoteRow {
                layout,
                x,
                y,
                h,
                inked: Cell::new(false),
            });
            y += h + NOTE_LINE_GAP * tt.k;
        }
        let rows = Rc::new((rows, line_h));
        *self.note_rows_cache.borrow_mut() = Some((key, rows.clone()));
        Ok(rows)
    }

    /// What a note's text takes in a content area `width` DIPs wide (see [`ToolTextExtent`]).
    /// A note without text (it shows its hint) takes nothing.
    pub fn note_extent(
        &self,
        width: f32,
        text_size: u8,
        lines: &[NoteLineDraw<'_>],
    ) -> Result<ToolTextExtent> {
        if note_is_empty(lines) {
            return Ok(ToolTextExtent::default());
        }
        let laid = self.note_rows(width, text_size, lines)?;
        let (rows, line_h) = (&laid.0, laid.1);
        let mut tops = Vec::new();
        for row in rows {
            tops.extend(
                layout_line_tops(&row.layout, row.h)
                    .into_iter()
                    .map(|t| row.y + t),
            );
        }
        Ok(ToolTextExtent {
            tops,
            line_step: line_h + NOTE_LINE_GAP * self.tool_text(text_size).k,
            height: NOTE_PAD_TOP + rows.last().map_or(0.0, |r| r.y + r.h),
        })
    }

    /// Each line of a note as [`FenceChrome::draw_note`] places it: its top in the content
    /// (before any scrolling) and its height, a wrapped line with all its lines on screen.
    pub fn note_row_spans(
        &self,
        width: f32,
        text_size: u8,
        lines: &[NoteLineDraw<'_>],
    ) -> Result<Vec<(f32, f32)>> {
        let laid = self.note_rows(width, text_size, lines)?;
        let rows = &laid.0;
        Ok(rows.iter().map(|r| (NOTE_PAD_TOP + r.y, r.h)).collect())
    }

    /// The place in a note's text nearest to point (`x`, `y`) of its content before any
    /// scrolling: the line, and the place in that line's drawn text in UTF-16 units. A point
    /// above or below the text takes the first or the last line.
    pub fn note_hit(
        &self,
        width: f32,
        text_size: u8,
        lines: &[NoteLineDraw<'_>],
        x: f32,
        y: f32,
    ) -> Result<(usize, usize)> {
        let laid = self.note_rows(width, text_size, lines)?;
        let rows = &laid.0;
        let gap = NOTE_LINE_GAP * self.tool_text(text_size).k;
        let y = y - NOTE_PAD_TOP;
        // A line owns its text and half the gap above and below it.
        let i = rows
            .iter()
            .position(|r| y < r.y + r.h + gap / 2.0)
            .unwrap_or(rows.len().saturating_sub(1));
        let Some(row) = rows.get(i) else {
            return Ok((0, 0));
        };
        let len = lines[i].text.encode_utf16().count();
        let hit = row.layout.hit_test_point(Vector2::new(
            x - row.x,
            (y - row.y).clamp(0.0, (row.h - 0.5).max(0.0)),
        ));
        let at = hit.text_position as usize + usize::from(hit.is_trailing_hit);
        Ok((i, at.min(len)))
    }

    /// The place one line on screen above (`dir` < 0) or below the caret at (`line`, `at`),
    /// at the caret's x. On the first and the last line the caret stays where it is.
    pub fn note_vertical(
        &self,
        width: f32,
        text_size: u8,
        lines: &[NoteLineDraw<'_>],
        line: usize,
        at: usize,
        dir: i8,
    ) -> Result<(usize, usize)> {
        let (x, top, h) = self.note_caret(width, text_size, lines, line, at)?;
        // The middle of the neighbouring line, whether it belongs to the same wrapped line
        // (right above or below) or to the next one (a gap away).
        let gap = NOTE_LINE_GAP * self.tool_text(text_size).k;
        let y = if dir < 0 {
            top - gap - h / 2.0
        } else {
            top + h + gap + h / 2.0
        };
        self.note_hit(width, text_size, lines, x, y)
    }

    /// Where the caret stands before place `at` (UTF-16 units) of line `line`'s drawn text:
    /// its x, its top and its height in content DIPs, before any scrolling.
    pub fn note_caret(
        &self,
        width: f32,
        text_size: u8,
        lines: &[NoteLineDraw<'_>],
        line: usize,
        at: usize,
    ) -> Result<(f32, f32, f32)> {
        let laid = self.note_rows(width, text_size, lines)?;
        let (rows, line_h) = (&laid.0, laid.1);
        let (Some(row), Some(text)) = (rows.get(line), lines.get(line)) else {
            return Ok((NOTE_PAD_X, NOTE_PAD_TOP, line_h));
        };
        let (x, top, h) = layout_caret(&row.layout, at, text.text.encode_utf16().count());
        Ok((row.x + x, NOTE_PAD_TOP + row.y + top, h))
    }

    /// Draws a note's lines from the top left, each wrapped to the width, at 文字大小
    /// `text_size` (0 to 3); a to-do gets a check box before its text, ticked ones in the
    /// accent with their text dimmed. `hint` shows in the secondary colour while the note has
    /// no text. `footer` (a script fence's status line) sits at the bottom in the secondary
    /// colour and the lines stop above it. The lines are moved up by `scroll` DIPs (a note
    /// taller than its fence), with the overlay `scrollbar` at the right. While the note is
    /// being edited, `edit` adds the selection and the caret; nothing else changes. `hot` is
    /// the line whose check box is under the pointer (true: held). A web address
    /// (`pecofence_core::note::links`) is drawn as a link, in the accent ink, the one at
    /// `link_hot` (line, start) underlined; while the note is edited it is plain text.
    /// `drag` moves the lines of a note in which a to-do is dragged ([`NoteDragDraw`]).
    /// Returns the check boxes and the links for hit-testing.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_note(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        width: f32,
        height: f32,
        text_size: u8,
        lines: &[NoteLineDraw<'_>],
        hint: &str,
        footer: Option<&str>,
        scroll: f32,
        scrollbar: Option<ScrollbarDraw>,
        edit: Option<&NoteEditDraw<'_>>,
        hot: Option<(usize, bool)>,
        link_hot: Option<(usize, usize)>,
        drag: Option<&NoteDragDraw<'_>>,
    ) -> Result<NoteDrawn> {
        session.clear(ColorF::TRANSPARENT);
        let tt = self.tool_text(text_size);
        let primary = session.create_solid_brush(theme.text_primary)?;
        let secondary = session.create_solid_brush(theme.text_secondary)?;
        // A link in a done to-do is dimmed as the line's text is.
        let link = session.create_solid_brush(theme.link_ink())?;
        let link_dim =
            session.create_solid_brush(with_alpha(theme.link_ink(), theme.text_secondary.a))?;
        let halo = ToolEdge::of(theme, Some(1.0 / scale.max(1.0)));
        let w = (width - 2.0 * NOTE_PAD_X).max(1.0);
        let height = match footer.filter(|f| !f.is_empty()) {
            Some(footer) => {
                let layout = TextLayout::new(footer, &self.note_footer_format, w, f32::MAX)?;
                let h = layout.metrics().height;
                let top = (height - h - 8.0).max(0.0);
                let at = Vector2::new(NOTE_PAD_X, top);
                // The footer's halo, as the lines above have it.
                if let Some(halo) = halo {
                    let format = &self.note_footer_format;
                    self.draw_edge(session, halo, &layout, footer, format, at);
                }
                session.draw_text_layout(at, &layout, &secondary);
                (top - 4.0).max(0.0)
            }
            None => height,
        };
        let has_footer = footer.is_some_and(|f| !f.is_empty());
        if note_is_empty(lines) {
            self.draw_caption(
                session,
                hint,
                &tt.body,
                &Rect::from_xywh(
                    NOTE_PAD_X,
                    NOTE_PAD_TOP,
                    w,
                    (height - NOTE_PAD_TOP).max(0.0),
                ),
                &secondary,
                text_edge(theme, theme.text_secondary, 1.0, false),
            );
            // A note that is being edited shows its hint until the first character, with
            // the caret before it.
            if edit.is_none() {
                return Ok(NoteDrawn::default());
            }
        }
        let laid = self.note_rows(width, text_size, lines)?;
        let (rows, line_h) = (&laid.0, laid.1);
        let px = Px::new(scale);
        let todo = TodoBrushes::new(session, theme)?;
        let selected = match edit {
            Some(e) if !e.selection.is_empty() => {
                Some(session.create_solid_brush(with_alpha(theme.accent, 0.4))?)
            }
            _ => None,
        };
        let mut boxes = Vec::new();
        let mut links = Vec::new();
        let top_of = |i: usize, row: &NoteRow| {
            let moved = drag.and_then(|d| d.offsets.get(i)).copied().unwrap_or(0.0);
            NOTE_PAD_TOP + row.y - scroll + moved
        };
        if let Some(shadow) = halo.and_then(|h| h.0.shadow)
            && let Ok(mut masks) = self.text_shadows.try_borrow_mut()
        {
            let lines: Vec<(NameText<'_>, Vector2)> = (rows.iter().zip(lines).enumerate())
                .map(|(i, (row, line))| (row, line, top_of(i, row)))
                .filter(|(row, _, y)| *y < height && y + row.h > 0.0)
                .map(|(row, line, y)| {
                    let caption = NameText {
                        layout: &row.layout,
                        text: line.text,
                        format: &tt.body,
                    };
                    (caption, Vector2::new(row.x, y))
                })
                .collect();
            masks.prepare(session, &lines, shadow);
        }
        // The lifted line of a drag comes last, over the others, on its plate; the others
        // are not drawn where it is.
        let lifted = drag
            .and_then(|d| d.lifted)
            .filter(|(i, _)| *i < rows.len().min(lines.len()));
        let lifted_plate = lifted.map(|(i, _)| {
            Rect::from_xywh(
                NOTE_PAD_X - SCRIPT_ROW_PAD_X,
                top_of(i, &rows[i]) - SCRIPT_ROW_PAD_Y,
                w + 2.0 * SCRIPT_ROW_PAD_X,
                rows[i].h + 2.0 * SCRIPT_ROW_PAD_Y,
            )
        });
        let mut under_lifted = match lifted_plate {
            Some(r) => Some(push_span_gap(
                session,
                Rect::from_xywh(0.0, 0.0, width, height),
                (r.top, r.bottom),
                true,
            )?),
            None => None,
        };
        let order = (0..rows.len().min(lines.len()))
            .filter(|i| lifted.is_none_or(|(l, _)| l != *i))
            .chain(lifted.map(|(i, _)| i));
        for i in order {
            let (line, row) = (&lines[i], &rows[i]);
            if let (Some((l, shown)), Some(r)) = (lifted, lifted_plate)
                && l == i
            {
                if let Some(layer) = under_lifted.take() {
                    pop_strip_fade(session, layer);
                }
                let plate =
                    session.create_solid_brush(with_alpha(theme.text_primary, 0.07 * shown))?;
                session.fill_rounded_rect(&RoundedRect::uniform(r, 4.0), &plate);
            }
            let y = top_of(i, row);
            if y >= height {
                // Under the fence's bottom edge (the lines after it are too, unless a drag
                // moves them).
                continue;
            }
            if y + row.h <= 0.0 {
                // Scrolled out above the fence.
                continue;
            }
            // A wrapped line that runs past the footer's top shows only its rows that fit whole,
            // so no text is drawn over the footer.
            let _clip = if has_footer && y + row.h > height {
                let fit = row
                    .layout
                    .hit_test_point(Vector2::new(0.0, height - y))
                    .bounds
                    .top;
                if fit <= 0.0 {
                    break;
                }
                Some(pecofence_platform::d2d::push_axis_aligned_clip(
                    session.raw(),
                    0.0,
                    y,
                    width,
                    y + fit,
                )?)
            } else {
                None
            };
            if let Some(done) = line.todo {
                let state = match hot {
                    Some((l, true)) if l == i => TodoBoxState::Pressed,
                    Some((l, false)) if l == i => TodoBoxState::Hover,
                    _ => TodoBoxState::Rest,
                };
                boxes.push((
                    i,
                    todo.draw(tt, session, px, (NOTE_PAD_X, y), line_h, done, state),
                ));
            }
            let len = line.text.encode_utf16().count();
            if let (Some(e), Some(fill)) = (edit, &selected) {
                for &(_, from, to, past_end) in e.selection.iter().filter(|s| s.0 == i) {
                    for r in layout_selection(&row.layout, from, to, len) {
                        session.fill_rect(
                            &Rect::from_xywh(
                                row.x + r.left,
                                y + r.top,
                                r.right - r.left,
                                r.bottom - r.top,
                            ),
                            fill,
                        );
                    }
                    if past_end {
                        // The line break is selected too: a short mark after the text.
                        let (cx, top, h) = layout_caret(&row.layout, len, len);
                        session.fill_rect(&Rect::from_xywh(row.x + cx, y + top, 0.3 * h, h), fill);
                    }
                }
            }
            let brush = if line.todo == Some(true) {
                &secondary
            } else {
                &primary
            };
            // The row is kept from the draw before: the ink and the underline that draw put
            // on its links come off (the pointer has left the link, the note is being edited
            // now, and the halo is the fence text's in any case).
            if row.inked.replace(false) {
                row.layout.clear_range_marks();
            }
            if let Some(halo) = halo {
                let at = Vector2::new(row.x, y);
                self.draw_edge(session, halo, &row.layout, line.text, &tt.body, at);
            }
            // After the halo, which stays the fence text's: the links take their ink.
            if edit.is_none() {
                for (from, to) in pecofence_core::note::links(line.text) {
                    let (start, count) = (from as u32, (to - from) as u32);
                    let ink = if line.todo == Some(true) {
                        &link_dim
                    } else {
                        &link
                    };
                    row.layout.set_range_brush(start, count, ink);
                    row.inked.set(true);
                    if link_hot == Some((i, from)) {
                        row.layout.set_range_underline(start, count);
                    }
                    for r in layout_selection(&row.layout, from, to, len) {
                        links.push((
                            i,
                            from,
                            Rect::from_xywh(
                                row.x + r.left,
                                y + r.top,
                                r.right - r.left,
                                r.bottom - r.top,
                            ),
                        ));
                    }
                }
            }
            session.draw_text_layout(Vector2::new(row.x, y), &row.layout, brush);
            if let Some((_, at)) = edit.and_then(|e| e.caret).filter(|c| c.0 == i) {
                let (cx, top, h) = layout_caret(&row.layout, at, len);
                session.fill_rect(
                    &Rect::from_xywh(px.snap(row.x + cx), y + top, px.hair(), h),
                    &primary,
                );
            }
        }
        if let Some(layer) = under_lifted.take() {
            pop_strip_fade(session, layer);
        }
        if let Some(bar) = scrollbar {
            draw_scrollbar(session, theme, &self.sort_glyph_format, width, bar)?;
        }
        Ok(NoteDrawn { boxes, links })
    }
}

/// A note without text: it shows its hint.
fn note_is_empty(lines: &[NoteLineDraw<'_>]) -> bool {
    lines
        .iter()
        .all(|l| l.text.trim().is_empty() && l.todo.is_none())
}

/// The caret before place `at` (UTF-16 units) of a laid-out line whose text is `len` units
/// long: its x, and the top and height of the line on screen it stands in, from the layout's
/// origin. The lines of one paragraph are equally high (see `layout_line_tops`).
fn layout_caret(layout: &TextLayout, at: usize, len: usize) -> (f32, f32, f32) {
    let r = if len > 0 && at >= len {
        layout.caret_bounds((len - 1) as u32, true)
    } else {
        layout.caret_bounds(at as u32, false)
    };
    let m = layout.metrics();
    let lines = m.line_count.max(1) as f32;
    let line_h = m.height / lines;
    let line = ((r.top + line_h / 2.0) / line_h)
        .floor()
        .clamp(0.0, lines - 1.0);
    (r.left, line * line_h, line_h)
}

/// The boxes that cover places `from..to` of a laid-out line (its text `len` units long),
/// one per line on screen, from the layout's origin.
fn layout_selection(layout: &TextLayout, from: usize, to: usize, len: usize) -> Vec<Rect> {
    let (ax, ay, line_h) = layout_caret(layout, from, len);
    let (bx, by, _) = layout_caret(layout, to, len);
    let mut out = Vec::new();
    let (mut y, mut left) = (ay, ax);
    while out.len() < 512 {
        if y + 0.5 >= by {
            // Right-to-left text (Hebrew, Arabic) has its start at the right and its end at
            // the left: the box runs between the two, whichever is the left one.
            out.push(Rect::from_xywh(left.min(bx), y, (bx - left).abs(), line_h));
            break;
        }
        // The last character of the line on screen at `y`: its box ends where the line does.
        let end = layout
            .hit_test_point(Vector2::new(1.0e6, y + line_h / 2.0))
            .bounds
            .right;
        out.push(Rect::from_xywh(left, y, (end - left).max(0.0), line_h));
        y += line_h;
        left = 0.0;
    }
    out
}

/// Tops of the lines `layout` (`height` DIPs high) wraps into, from its own top. The lines
/// of one paragraph are equally high (a character's own box, which a hit test gives, can
/// start a little below its line's top).
fn layout_line_tops(layout: &TextLayout, height: f32) -> Vec<f32> {
    let mut tops = Vec::new();
    let lines = layout.metrics().line_count.max(1);
    for line in 0..lines {
        tops.push(height * line as f32 / lines as f32);
    }
    tops
}

impl ToolText {
    /// A to-do's check box edge in DIPs (whole DIPs, 16 at the normal size).
    fn box_edge(&self) -> f32 {
        (NOTE_BOX * self.k).round()
    }

    /// Room a to-do's check box takes before its text.
    fn todo_room(&self) -> f32 {
        self.box_edge() + (NOTE_BOX_GAP * self.k).round()
    }
}

impl FenceChrome {
    /// The format of a plugin row in a size or weight of its own (`size` over the normal text
    /// size of `tt`), made once and kept.
    fn script_row_format(&self, tt: &ToolText, size: f32, bold: bool) -> Result<TextFormat> {
        self.plugin_format(TOOL_TEXT_SIZES[1] * tt.k * size, bold, false)
    }

    /// A plugin row's format at `dip` (whole DIPs), bold or not; `display`: the clock's light
    /// display face on one line (a `fit` row). Made once and kept, the 32 used last.
    fn plugin_format(&self, dip: f32, bold: bool, display: bool) -> Result<TextFormat> {
        let key = (dip.round().max(1.0) as u32, bold, display);
        let mut fonts = self.row_fonts.borrow_mut();
        if let Some(i) = fonts.iter().position(|(k, _)| *k == key) {
            let kept = fonts.remove(i);
            fonts.insert(0, kept);
            return Ok(fonts[0].1.clone());
        }
        let weight = match (bold, display) {
            (true, _) => FontWeight(600),
            (false, true) => FontWeight(300),
            (false, false) => FontWeight::NORMAL,
        };
        let face = if display { font_display() } else { font_text() };
        let format = Self::build_tool_format(face, key.0 as f32, weight, !display)?;
        fonts.insert(0, (key, format.clone()));
        fonts.truncate(32);
        Ok(format)
    }

    /// A script fence's footer for a content area `width` DIPs wide: `full` (the script's name
    /// and the status) when it fits on its one line, else `short` (the status alone: the title
    /// names the fence), cut with an ellipsis when that is too wide as well. The second value
    /// names the choice for the log.
    pub fn script_footer(&self, full: &str, short: &str, width: f32) -> (String, &'static str) {
        let w = (width - 2.0 * NOTE_PAD_X).max(1.0);
        if full.is_empty() || crate::text::measure_width(full, &self.note_footer_format) <= w {
            return (full.to_string(), "full");
        }
        let text = if short.is_empty() { full } else { short };
        (
            crate::text::fit_width(text, &self.note_footer_format, w),
            "short",
        )
    }

    /// 脚本栅栏: the rows a script printed, from the top left, each wrapped to the width, at
    /// 文字大小 `text_size` (0 to 3): a to-do's check box, an icon, the text in its colour;
    /// `---` a hairline. A clickable row or button under the pointer gets a plate, and a row
    /// an arrow when it opens something: `hover` lists the rows and cells whose plate shows
    /// and how far it has faded in (0 to 1); the one held (`pressed`) gets the lighter pressed
    /// fill. `footer` sits at the bottom and the rows stop above it, as in
    /// [`Self::draw_note`]. Returns each clickable row's index and plate (surface DIPs), and
    /// how the rows scroll.
    ///
    /// The rows scroll up by `scroll.offset` DIPs; the first `scroll.pinned_rows` stay where
    /// they are, and the others scroll under them. A fence too short for the pinned rows to
    /// leave [`SCRIPT_PIN_MIN_BAND`] DIPs to the others scrolls everything instead.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_script(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        width: f32,
        height: f32,
        text_size: u8,
        rows: &[ScriptRowDraw<'_>],
        hover: &[((usize, usize), f32)],
        pressed: Option<(usize, usize)>,
        bitmaps: &RefCell<crate::bitmaps::BitmapCache>,
        hint: &str,
        footer: &str,
        scroll: &ScriptScroll<'_>,
    ) -> Result<ScriptDrawn> {
        self.edit_placed.replace(None);
        self.edit_row.set(None);
        let draw = |pinned_rows: usize| {
            self.draw_script_pass(
                session,
                theme,
                scale,
                (width, height),
                text_size,
                rows,
                (hover, pressed),
                bitmaps,
                (hint, footer),
                pinned_rows,
                scroll,
            )
        };
        draw(scroll.pinned_rows).and_then(|drawn| {
            let short = scroll.pinned_rows > 0
                && drawn.band.top > 0.0
                && drawn.band.height < SCRIPT_PIN_MIN_BAND;
            if short { draw(0) } else { Ok(drawn) }
        })
    }

    /// The icon face `dip` DIPs tall, centred in its box, on one line: made once and kept,
    /// the 8 used last (a button with a glyph of its own size made it at every frame).
    fn glyph_format(&self, dip: f32) -> Result<TextFormat> {
        let key = (dip * 64.0).round().max(64.0) as u32;
        let mut fonts = self.glyph_fonts.borrow_mut();
        if let Some(i) = fonts.iter().position(|(k, _)| *k == key) {
            let kept = fonts.remove(i);
            fonts.insert(0, kept);
            return Ok(fonts[0].1.clone());
        }
        let format = TextFormat::with_locale(
            crate::theme::font_icons(),
            key as f32 / 64.0,
            FontWeight::NORMAL,
            text_locale(),
        )?
        .with_alignment(TextAlignment::Center)
        .with_paragraph_alignment(ParagraphAlignment::Center)
        .with_word_wrapping(WordWrapping::NoWrap);
        fonts.insert(0, (key, format.clone()));
        fonts.truncate(8);
        Ok(format)
    }

    /// One drawing of [`Self::draw_script`] with `pinned_rows` rows held in place.
    #[allow(clippy::too_many_arguments)]
    fn draw_script_pass(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        size: (f32, f32),
        text_size: u8,
        rows: &[ScriptRowDraw<'_>],
        pointer: (&[((usize, usize), f32)], Option<(usize, usize)>),
        bitmaps: &RefCell<crate::bitmaps::BitmapCache>,
        texts: (&str, &str),
        pinned_rows: usize,
        scroll: &ScriptScroll<'_>,
    ) -> Result<ScriptDrawn> {
        let (width, height) = size;
        let (hover, pressed) = pointer;
        let (hint, footer) = texts;
        session.clear(ColorF::TRANSPARENT);
        let tt = self.tool_text(text_size);
        let primary = session.create_solid_brush(theme.text_primary)?;
        let secondary = session.create_solid_brush(theme.text_secondary)?;
        let halo = ToolEdge::of(theme, Some(1.0 / scale.max(1.0)));
        let w = (width - 2.0 * NOTE_PAD_X).max(1.0);
        let has_footer = !footer.is_empty();
        let height = if has_footer {
            let layout = TextLayout::new(footer, &self.note_footer_format, w, f32::MAX)?;
            let h = layout.metrics().height;
            let top = (height - h - 8.0).max(0.0);
            let at = Vector2::new(NOTE_PAD_X, top);
            // The footer's halo, as the lines above have it.
            if let Some(halo) = halo {
                let format = &self.note_footer_format;
                self.draw_edge(session, halo, &layout, footer, format, at);
            }
            session.draw_text_layout(at, &layout, &secondary);
            (top - 4.0).max(0.0)
        } else {
            height
        };
        let line_h = TextLayout::new("Ag", &tt.body, w, f32::MAX)?
            .metrics()
            .height;
        let row_step = line_h + 2.0 * SCRIPT_ROW_PAD_Y;
        if script_is_empty(rows) {
            self.draw_caption(
                session,
                hint,
                &tt.body,
                &Rect::from_xywh(
                    NOTE_PAD_X,
                    NOTE_PAD_TOP,
                    w,
                    (height - NOTE_PAD_TOP).max(0.0),
                ),
                &secondary,
                text_edge(theme, theme.text_secondary, 1.0, false),
            );
            return Ok(ScriptDrawn {
                painted: Records::default(),
                band: ScriptBand {
                    top: 0.0,
                    height,
                    content: 0.0,
                    offset: 0.0,
                },
                row_step,
                follow: None,
                tops: Vec::new(),
                regions: Vec::new(),
                rows_end: 0.0,
            });
        }
        let px = Px::new(scale);
        let plate = session.create_solid_brush(with_alpha(theme.text_primary, 0.07))?;
        let arrow_brush = session.create_solid_brush(theme.text_secondary)?;
        let rule = session.create_solid_brush(with_alpha(theme.text_primary, 0.14))?;
        let todo = TodoBrushes::new(session, theme)?;
        let separator_h = (SCRIPT_SEPARATOR_H * tt.k).round();
        let arrow_w = (SCRIPT_ARROW_W * tt.k).round();
        let glyph_w = (14.0 * tt.k).round();
        let mut painted = Records::default();
        let mut regions = Vec::new();
        let area_clip = |top: f32, bottom: f32, parent: Option<u16>| PaintClip {
            rect: Rect {
                left: 0.0,
                top,
                right: width,
                bottom,
            },
            radius: 0.0,
            region: None,
            parent,
        };
        let surface = painted.clip(area_clip(0.0, size.1, None));
        // A `fit` row's text is sized for the room the other rows leave it, as the clock's time
        // is for its fence.
        let others = (rows.iter())
            .filter(|r| !r.hidden && r.fit.is_none() && r.parent.is_none())
            .count();
        let fit_h =
            (height - NOTE_PAD_TOP - others as f32 * row_step).max(CLOCK_BASE_H * CLOCK_SCALE_MIN);
        // A one-line box's text stands this far in from its frame; a bar under a row's text.
        let old = scroll.old_sizes;
        let box_x = match old {
            true => (controls::OLD_FIELD_PAD_X * tt.k).round(),
            false => (controls::FIELD_PAD_X * tt.k).round(),
        };
        let select_x = (controls::SELECT_PAD_X * tt.k).round();
        let (bar_gap, bar_h) = ((3.0 * tt.k).round(), (3.0 * tt.k).round().max(2.0));
        // The rows before `pinned` stay in place; from there on, the band scrolls: `y` is where
        // the next row goes on the surface (the offset already taken off), `band_top` where the
        // band starts, and the clip keeps its rows out of the pinned ones and of the footer.
        let pinned = pinned_rows.min(rows.len());
        let offset = scroll.offset.max(0.0);
        let mut in_band = pinned == 0;
        let mut band_top = 0.0f32;
        // The clip of the rows painted now: the surface for the pinned ones, then the band.
        let mut clip = if in_band {
            painted.clip(area_clip(0.0, height, Some(surface)))
        } else {
            surface
        };
        // The first row's text stands where a note's first line does: a note and a script
        // fence side by side start their text on one line.
        let mut y = NOTE_PAD_TOP - if in_band { offset } else { 0.0 };
        let mut band_clip = if in_band {
            Some(pecofence_platform::d2d::push_axis_aligned_clip(
                session.raw(),
                0.0,
                0.0,
                width,
                height,
            )?)
        } else {
            None
        };
        // The row to report the place of: where it starts, until the row after it begins.
        let mut follow_open: Option<f32> = None;
        let mut follow = None;
        // Where the band's first line stands at offset 0, and the offset of each line's top.
        let mut band_y0 = NOTE_PAD_TOP;
        let mut tops = Vec::new();
        // Whether a row was drawn yet, and whether the last one was a control.
        let mut before: Option<(bool, bool)> = None;
        for (i, row) in rows.iter().enumerate() {
            // A row inside a container: its container draws it.
            if row.parent.is_some() {
                continue;
            }
            if let Some(start) = follow_open.take() {
                follow = Some((start - SCRIPT_ROW_PAD_Y + offset - band_top, y - start));
            }
            if !row.hidden && !row.separator {
                // A line to tick: a plugin's to-do row, or a row of check boxes alone.
                let ticks = (row.check && !old)
                    || (!row.cells.is_empty()
                        && (row.cells.iter()).all(|c| c.checkbox.is_some() && c.line > 0.0));
                let control = ticks
                    || row.line.is_some()
                    || row.container
                    || row.cells.iter().any(|c| c.line > 0.0);
                match before {
                    _ if old => {}
                    Some((_, true)) if ticks => y -= 2.0 * SCRIPT_ROW_PAD_Y,
                    Some((last, _)) if last || control => y += SCRIPT_CONTROL_GAP,
                    _ => {}
                }
                before = Some((control, ticks));
            }
            if !in_band && i == pinned {
                band_top = (y - SCRIPT_ROW_PAD_Y).max(0.0);
                if band_top > 0.0 && height - band_top < SCRIPT_PIN_MIN_BAND {
                    // Too little room for the rows left: `draw_script` draws again with
                    // everything scrolling, so these are not drawn for nothing.
                    return Ok(ScriptDrawn {
                        painted: Records::default(),
                        band: ScriptBand {
                            top: band_top,
                            height: (height - band_top).max(0.0),
                            content: 0.0,
                            offset: 0.0,
                        },
                        row_step,
                        follow: None,
                        tops: Vec::new(),
                        regions: Vec::new(),
                        rows_end: 0.0,
                    });
                }
                clip = painted.clip(area_clip(band_top, height, Some(surface)));
                in_band = true;
                band_y0 = band_top + SCRIPT_ROW_PAD_Y;
                y = band_top + SCRIPT_ROW_PAD_Y - offset;
                band_clip = Some(pecofence_platform::d2d::push_axis_aligned_clip(
                    session.raw(),
                    0.0,
                    band_top,
                    width,
                    height.max(band_top),
                )?);
            }
            if scroll.follow_row == Some(i) && !row.hidden {
                follow_open = Some(y);
            }
            if row.separator {
                if script_row_in_view(in_band, band_top, height, y, separator_h) {
                    let line_y = px.snap(y - SCRIPT_ROW_PAD_Y + separator_h / 2.0);
                    session.fill_rect(&Rect::from_xywh(NOTE_PAD_X, line_y, w, px.hair()), &rule);
                }
                y += separator_h;
                continue;
            }
            if row.hidden {
                continue;
            }
            if row.container {
                // Its box is the content's: from the text's left edge to its right one, as a
                // text box's frame (its border is in line with the fence's title).
                let top = y;
                let from = tops.len();
                let h = self.draw_container(
                    session,
                    theme,
                    tt,
                    px,
                    rows,
                    i,
                    (NOTE_PAD_X, top),
                    (w, line_h),
                    (if in_band { band_top } else { 0.0 }, height),
                    (hover, pressed),
                    (halo, bitmaps),
                    (&mut painted, clip),
                    (&mut tops, &mut regions, scroll.thumbs),
                )?;
                // The wheel rests on the tops of its rows and text lines: a box's top at the
                // band's top.
                if in_band {
                    flex::stops(&mut tops, from, offset - band_top);
                } else {
                    tops.truncate(from);
                }
                y = top + h + 2.0 * SCRIPT_ROW_PAD_Y;
                continue;
            }
            if let Some(picture) = &row.image {
                // Centred, as tall as asked but never wider than the fence, in its own ratio.
                let area_w = (width - 2.0 * NOTE_PAD_X).max(1.0);
                let ratio = picture.image.width as f32 / picture.image.height.max(1) as f32;
                let mut h = picture.height.max(8.0);
                let mut w = h * ratio;
                if w > area_w {
                    w = area_w;
                    h = w / ratio;
                }
                if in_band {
                    tops.push(y + offset - band_y0);
                }
                let x = NOTE_PAD_X + (area_w - w) / 2.0;
                if script_row_in_view(in_band, band_top, height, y, h)
                    && let Ok(bitmap) =
                        bitmaps
                            .borrow_mut()
                            .get_or_upload(session, picture.key, picture.image)
                {
                    session.draw_bitmap(&bitmap, &Rect::from_xywh(x, y, w, h), 1.0);
                }
                if row.hover {
                    painted.push(i, Part::Row, Rect::from_xywh(x, y, w, h), clip, None);
                }
                y += h + 2.0 * SCRIPT_ROW_PAD_Y;
                continue;
            }
            // A chart or a drawing: as tall as the plugin asked, as wide as the fence (a drawing
            // from its very edges, as `pf.fence.width` says).
            let drawn_h = row
                .chart
                .map(Chart::tall)
                .or(row.canvas.map(|(c, _)| c.height));
            if let Some(h) = drawn_h {
                if in_band {
                    tops.push(y + offset - band_y0);
                }
                let area = match row.chart {
                    Some(_) => Rect::from_xywh(NOTE_PAD_X, y, w, h),
                    None => Rect::from_xywh(0.0, y, width, h),
                };
                // The row's record first: a step of its drawing that takes the pointer by
                // itself is painted over it.
                let own = row
                    .hover
                    .then(|| painted.push(i, Part::Row, area, clip, None));
                if script_row_in_view(in_band, band_top, height, y, h) {
                    match (row.chart, row.canvas) {
                        (Some(chart), _) => self.draw_chart(session, theme, chart, area)?,
                        (None, Some((canvas, pictures))) => {
                            let records = Some((&mut painted, i, clip, own));
                            self.draw_canvas(
                                session, theme, canvas, pictures, area, bitmaps, records,
                            )?
                        }
                        _ => {}
                    }
                }
                y += h + 2.0 * SCRIPT_ROW_PAD_Y;
                continue;
            }
            if !row.cells.is_empty() {
                if in_band {
                    tops.push(y + offset - band_y0);
                }
                let room = cells::CellsRoom::of_fence(width);
                let laid = self.measure_cells(tt, room, line_h, y, row.cells)?;
                let h = laid.height;
                // A row with its own menu, tip, click or `hover: "event"`: where its cells take
                // nothing, the row has the pointer (it stands behind its cells).
                let own = row.hover.then(|| {
                    let area = Rect::from_xywh(
                        NOTE_PAD_X,
                        y - SCRIPT_ROW_PAD_Y,
                        w,
                        h + 2.0 * SCRIPT_ROW_PAD_Y,
                    );
                    painted.push(i, Part::Row, area, clip, None)
                });
                self.paint_cells(
                    session,
                    theme,
                    tt,
                    px,
                    line_h,
                    i,
                    row.cells,
                    &laid,
                    (hover, pressed),
                    (bitmaps, halo),
                    (&mut painted, clip, own),
                )?;
                y += h + 2.0 * SCRIPT_ROW_PAD_Y;
                continue;
            }
            let mut x = NOTE_PAD_X;
            if row.todo.is_some() {
                x += tt.todo_room();
            }
            // A Segoe Fluent Icons character in that font, an emoji in the text's.
            let icon = match row.icon {
                Some(icon) if is_icon_text(icon) => {
                    Some(self.layout_in(icon, &tt.icon, w, f32::MAX)?)
                }
                Some(icon) => Some(self.layout_in(icon, &tt.body, w, f32::MAX)?),
                None => None,
            };
            let text_x = x + icon.as_ref().map_or(0.0, |l| {
                l.metrics().width_including_trailing_whitespace + 6.0 * tt.k
            });
            let arrow = if row.opens { arrow_w } else { 0.0 };
            // A one-line box: the text inside its frame.
            let inset = match row.line {
                _ if row.dropdown => select_x,
                Some(_) => box_x,
                None => 0.0,
            };
            // A drop-down's text ends before the column of its glyph, a date's too.
            let chevron = match row.glyph_column() {
                Some(column) => ((column * tt.k).round() - inset).max(0.0),
                None => 0.0,
            };
            // A box's `paddingRight` keeps its text that far from its frame's right edge (a
            // button stands in its corner).
            let more_right = match row.style.map(|s| s.padding[1]) {
                Some(pecofence_plugin_host::view::Len::Px(v)) if row.line.is_some() => {
                    (v - inset).max(0.0)
                }
                _ => 0.0,
            };
            let text_w =
                (width - text_x - NOTE_PAD_X - arrow - 2.0 * inset - chevron - more_right).max(1.0);
            // A `fit` row: its text or its short form, at the size the fence gives it.
            let (text, fit_dip) = match row.fit {
                Some(short) => {
                    let (shown, _) = self.clock_time(width, fit_h, row.text, &[short], "");
                    (
                        shown,
                        Some(self.clock_text_sizes(width, fit_h, shown, "").0),
                    )
                }
                None => (row.text, None),
            };
            let placeholder = row.line.is_some_and(|(value, ..)| value.is_empty());
            let text = match row.line {
                Some((_, hint, _)) if placeholder => hint,
                Some((value, ..)) => value,
                None => text,
            };
            let base_dip = fit_dip.unwrap_or(TOOL_TEXT_SIZES[1] * tt.k * row.size);
            let format = match fit_dip {
                Some(dip) => self.plugin_format(dip, row.bold, true)?,
                None if row.size != 1.0 || row.bold => {
                    self.script_row_format(tt, row.size, row.bold)?
                }
                None => tt.body.clone(),
            };
            let one_line;
            let lines = row.line.map_or(1, |l| l.2);
            // A box that is typed in shows its whole line, moved under the caret, not cut.
            let typed = row.edit.as_ref().filter(|_| row.line.is_some());
            // The text of a box that can be typed in is laid out with GDI's advances (it does
            // not move when today's editor opens over it); the fence's own editor keeps them.
            let gdi = row.line.is_some() && !row.dropdown && !row.read_only;
            let text = if row.line.is_some() && lines == 1 && typed.is_none() {
                one_line = match gdi {
                    true => self.fit_box_line(text, &format, text_w, scale)?,
                    false => self.fit_width(text, &format, text_w),
                };
                one_line.as_str()
            } else {
                text
            };
            let text = if text.is_empty() { " " } else { text };
            let layout = match (typed, gdi) {
                // (One line never goes on under itself.)
                (Some(_), _) | (_, true) if lines == 1 => {
                    self.layout_typed(text, &format, box_edit::ONE_LINE, scale)?
                }
                (_, true) => self.layout_typed(text, &format, text_w, scale)?,
                (_, false) => self.layout_in(text, &format, text_w, f32::MAX)?,
            };
            // A box of several lines is as tall as they are; more text is cut off at its bottom.
            // (A line with GDI's advances is a part of a pixel taller than the line 0.5.6
            // laid out: with its sizes, its line.)
            let text_h = match lines {
                1 if old && row.line.is_some() => line_h,
                1 => layout.metrics().height.max(line_h),
                n => line_h * n as f32,
            };
            // A box is as tall as a WinUI control, its text in the middle of it.
            let (field_h, box_y) = controls::field_size(tt.k, text_h, lines, old);
            // (With 0.5.6's sizes a to-do row is a line of text.)
            let tall_check = row.check && !old;
            let boxed = row.line.is_some() || tall_check;
            // A box's text stands in its plate, which covers whole pixels.
            let text_y = if boxed { px.snap(y) + box_y } else { y };
            let mut h = if boxed { field_h } else { text_h };
            if row.progress.is_some() {
                h += bar_gap + bar_h;
            }
            if in_band {
                tops.extend(
                    layout_line_tops(&layout, text_h)
                        .into_iter()
                        .map(|t| text_y + offset - band_y0 + t),
                );
            }
            if row.edit.is_some() && row.line.is_some() && !row.dropdown {
                self.edit_row
                    .set(Some((i, Rect::from_xywh(NOTE_PAD_X, y, w, h))));
            }
            if !script_row_in_view(in_band, band_top, height, y, h) {
                y += h + 2.0 * SCRIPT_ROW_PAD_Y;
                continue;
            }
            // A row that runs past the footer's top shows only its lines that fit whole.
            let fit = if has_footer && y + h > height {
                layout
                    .hit_test_point(Vector2::new(0.0, height - y))
                    .bounds
                    .top
            } else {
                h
            };
            if fit <= 0.0 {
                y += h + 2.0 * SCRIPT_ROW_PAD_Y;
                continue;
            }
            let _fit_clip = if fit < h {
                Some(pecofence_platform::d2d::push_axis_aligned_clip(
                    session.raw(),
                    0.0,
                    y,
                    width,
                    y + fit,
                )?)
            } else {
                None
            };
            // The first row's plate starts at the content's top edge, a DIP under where the
            // others' would: its round corners stay whole.
            // (A to-do row of a plugin: its plate is the row, which the next such row touches.)
            let plate_pad = match tall_check {
                true => 0.0,
                false => SCRIPT_ROW_PAD_Y,
            };
            let plate_top = (y - plate_pad).max(if in_band { band_top - offset } else { 0.0 });
            let plate_rect = Rect::from_xywh(
                NOTE_PAD_X - SCRIPT_ROW_PAD_X,
                plate_top,
                w + 2.0 * SCRIPT_ROW_PAD_X,
                y + h + plate_pad - plate_top,
            );
            // How far this row's plate has faded in, and how far the pointer has taken a blur
            // off.
            let hot = if row.clickable {
                fade_of(hover, (i, 0))
            } else {
                0.0
            };
            let reveal = fade_of(hover, (i, 0));
            let field = Rect::from_xywh(NOTE_PAD_X, y, w, field_h);
            if row.line.is_some() {
                // Only a drop-down has a held look (a box that is typed in keeps its look
                // until its editor opens over it).
                let state = (hot, row.dropdown && pressed == Some((i, 0)));
                let kind = controls::field_plate(row);
                controls::draw_plate(session, theme, px, &plate, field, kind, state)?;
                if row.edit.is_some() && !row.dropdown {
                    controls::draw_focus_line(session, theme, px, &plate, field)?;
                }
                if row.read_only {
                } else if row.dropdown {
                    self.draw_dropdown_chevron(session, tt, field, &secondary)?;
                } else if row.calendar || row.clock {
                    self.draw_field_glyph(session, tt, field, &secondary, row.clock)?;
                }
            } else if hot > 0.0 && row.todo.is_none() {
                // (A to-do row answers the pointer with its box, as a check box.)
                // Held: the pressed fill, lighter than the hover's (as a WinUI list row).
                let strength = if pressed == Some((i, 0)) { 0.04 } else { 0.07 };
                plate.set_color(with_alpha(theme.text_primary, strength * hot));
                session.fill_rounded_rect(&RoundedRect::uniform(plate_rect, 4.0), &plate);
            }
            if let Some(done) = row.todo {
                let state = TodoBoxState::of(hot, pressed == Some((i, 0)));
                todo.draw(tt, session, px, (NOTE_PAD_X, text_y), line_h, done, state);
            }
            if let Some(icon) = &icon {
                session.draw_text_layout_color(Vector2::new(x, text_y), icon, &primary);
            }
            let own = match row.color {
                Some(c) => Some(session.create_solid_brush(c)?),
                None => None,
            };
            let (brush, color) = match (&own, row.todo) {
                (Some(b), _) => (b, row.color.unwrap_or(theme.text_primary)),
                (None, Some(true)) => (&secondary, theme.text_secondary),
                (None, _) if placeholder => (&secondary, theme.text_secondary),
                (None, _) => (&primary, theme.text_primary),
            };
            // A text with GDI's advances starts on a whole pixel, as each of its glyphs
            // stands on one (`typed_origin`).
            let at = match gdi {
                true => typed_origin(px, text_x + inset, text_y),
                false => Vector2::new(text_x + inset, text_y),
            };
            let _box_clip = if lines > 1 {
                Some(pecofence_platform::d2d::push_axis_aligned_clip(
                    session.raw(),
                    field.left,
                    field.top,
                    field.right,
                    field.bottom - box_y / 2.0,
                )?)
            } else {
                None
            };
            if !row.spans.is_empty() {
                // Pieces of one line side by side; the one that reaches the edge ends with an
                // ellipsis.
                let bold = self.plugin_format(base_dip, true, fit_dip.is_some())?;
                let (mut sx, right) = (at.x, at.x + text_w);
                for span in row.spans {
                    if sx >= right - 1.0 {
                        break;
                    }
                    let f = if span.bold { &bold } else { &format };
                    let shown = self.fit_width(&span.text, f, right - sx);
                    let l = self.layout_in(&shown, f, f32::MAX, f32::MAX)?;
                    let own = plugin_color(theme, span.color.as_deref());
                    let c = own.unwrap_or(color);
                    let spot = Vector2::new(sx, at.y);
                    if row.blur {
                        self.draw_text_blurred(session, &l, &shown, f, spot, c, reveal)?;
                    } else {
                        if let (Some(halo), None, None) = (halo, &own, row.color) {
                            self.draw_edge(session, halo, &l, &shown, f, spot);
                        }
                        let b = session.create_solid_brush(c)?;
                        session.draw_text_layout_color(spot, &l, &b);
                    }
                    sx += l.metrics().width_including_trailing_whitespace;
                }
            } else if row.blur {
                self.draw_text_blurred(session, &layout, text, &format, at, color, reveal)?;
            } else if let Some(edit) = typed {
                // One line shows in the box's whole height, several lines in theirs.
                let room = match lines {
                    1 => Rect::from_xywh(at.x, field.top, text_w, field.height()),
                    _ => Rect::from_xywh(at.x, at.y, text_w, text_h),
                };
                let looks = (theme, px);
                self.paint_edit(session, looks, (i, edit), &layout, at, (room, field), color)?;
            } else {
                // A row in a colour of its own keeps it bare: the halo is the fence text's.
                if let (Some(halo), None) = (halo, &own) {
                    self.draw_edge(session, halo, &layout, text, &format, at);
                }
                session.draw_text_layout_color(at, &layout, brush);
            }
            if let Some(done) = row.progress {
                // A thin bar under the text, filled to `done` in the row's colour or the accent.
                let top = text_y + text_h + bar_gap;
                let bar_w = (width - text_x - NOTE_PAD_X).max(1.0);
                let bar = |w: f32| {
                    RoundedRect::uniform(Rect::from_xywh(text_x, top, w, bar_h), bar_h / 2.0)
                };
                rule.set_color(look::BAR_GROUND.of(theme.text_primary.r > 0.5));
                session.fill_rounded_rect(&bar(bar_w), &rule);
                rule.set_color(with_alpha(theme.text_primary, 0.14));
                if done > 0.0 {
                    let fill = session.create_solid_brush(row.color.unwrap_or(theme.accent))?;
                    session.fill_rounded_rect(&bar((bar_w * done).max(bar_h)), &fill);
                }
            }
            if hot > 0.0 && row.opens {
                arrow_brush.set_color(with_alpha(theme.text_secondary, hot));
                session.draw_text(
                    OPEN_GLYPH,
                    &tt.glyph,
                    &Rect::from_xywh(width - NOTE_PAD_X - glyph_w, y, glyph_w, line_h),
                    &arrow_brush,
                );
            }
            if row.clickable || row.hover {
                // A one-line box's area is its field: its editor opens over it.
                let area = if row.line.is_some() {
                    field
                } else {
                    plate_rect
                };
                painted.push(i, Part::Row, area, clip, None);
            }
            y += h + 2.0 * SCRIPT_ROW_PAD_Y;
        }
        if let Some(start) = follow_open.take() {
            follow = Some((start - SCRIPT_ROW_PAD_Y + offset - band_top, y - start));
        }
        // The lowest edge of the last row, were nothing scrolled.
        let rows_end = (y + offset - 2.0 * SCRIPT_ROW_PAD_Y).max(0.0);
        // Nothing after the pinned rows: an empty band under them.
        let content = if in_band {
            (y + offset - band_top).max(0.0)
        } else {
            band_top = (y - SCRIPT_ROW_PAD_Y).max(0.0);
            0.0
        };
        // Rows taller than the band end on a line's top, as a note does: the first line top from
        // which the last row shows.
        let band_h = (height - band_top).max(0.0);
        let over = content - band_h;
        let content = if over > 0.0 {
            tops.iter()
                .copied()
                .find(|t| *t >= over - 0.5)
                .unwrap_or(over)
                + band_h
        } else {
            content
        };
        let band = ScriptBand {
            top: band_top,
            height: band_h,
            content,
            offset,
        };
        // The bar is drawn over the rows, outside their clip.
        // Where a row that is dragged would go: a line along the top or the bottom of the row
        // that marks the gap, inside the band.
        for (i, p) in painted.items.iter().enumerate() {
            let below = rows.get(p.row).and_then(|r| r.insert);
            if let (Some(below), Part::Row, Some(shown)) = (below, p.part, painted.shown(i)) {
                let y = if below { p.rect.bottom } else { p.rect.top };
                if y >= shown.top - 1.0 && y <= shown.bottom + 1.0 {
                    let accent = session.create_solid_brush(theme.accent)?;
                    let line = Rect::from_xywh(p.rect.left, y - 1.0, p.rect.width(), 2.0);
                    session.fill_rounded_rect(&RoundedRect::uniform(line, 1.0), &accent);
                }
            }
        }
        drop(band_clip);
        if let Some(bar) = (scroll.bar)(band) {
            draw_scrollbar(session, theme, &self.sort_glyph_format, width, bar)?;
        }
        Ok(ScriptDrawn {
            painted,
            band,
            row_step,
            follow,
            tops,
            regions,
            rows_end,
        })
    }

    /// The chevron of a drop-down at the right end of its `field`: the combo box's glyph in
    /// its size, its margin in from the right.
    fn draw_dropdown_chevron(
        &self,
        session: &DrawingSession<'_>,
        tt: &ToolText,
        field: Rect,
        brush: &Brush,
    ) -> Result<()> {
        let size = look::COMBO_BOX_DROP_DOWN_GLYPH_FONT_SIZE * tt.k;
        let format = self.glyph_format(size)?;
        let right = field.right - (look::COMBO_BOX_DROP_DOWN_GLYPH_MARGIN_RIGHT * tt.k).round();
        let on = Rect::from_xywh(right - size, field.top, size, field.height());
        session.draw_text("\u{E70D}", &format, &on, brush);
        Ok(())
    }

    /// The glyph of a date (a calendar, as on WinUI's CalendarDatePicker) or of a time of day
    /// (`clock`) at the right end of its `field`, in the middle of its column.
    fn draw_field_glyph(
        &self,
        session: &DrawingSession<'_>,
        tt: &ToolText,
        field: Rect,
        brush: &Brush,
        clock: bool,
    ) -> Result<()> {
        let format = self.glyph_format(look::FIELD_GLYPH_FONT_SIZE * tt.k)?;
        let column = (look::CALENDAR_DATE_PICKER_GLYPH_COLUMN_WIDTH * tt.k).round();
        let on = Rect::from_xywh(field.right - column, field.top, column, field.height());
        // Segoe Fluent Icons: Calendar (E787), Clock (E917).
        let glyph = if clock { "\u{E917}" } else { "\u{E787}" };
        session.draw_text(glyph, &format, &on, brush);
        Ok(())
    }

    /// `layout` (of `text` in `format`) at `at` in `color`, blurred: its blurred shape (a mask
    /// kept as a text shadow's), crossing over to the sharp text as the pointer comes onto it
    /// (`reveal`, 0 to 1).
    #[allow(clippy::too_many_arguments)]
    fn draw_text_blurred(
        &self,
        session: &DrawingSession<'_>,
        layout: &TextLayout,
        text: &str,
        format: &TextFormat,
        at: Vector2,
        color: ColorF,
        reveal: f32,
    ) -> Result<()> {
        if reveal < 1.0 {
            let blurred = with_alpha(color, color.a * (1.0 - reveal));
            if let Ok(mut masks) = self.text_shadows.try_borrow_mut() {
                let caption = NameText {
                    layout,
                    text,
                    format,
                };
                let shape = TextShadow {
                    color: blurred,
                    soft: Some((PLUGIN_BLUR_DIP, 0.0)),
                    passing: true,
                    moving: false,
                };
                masks.draw(session, caption, at, shape);
            }
        }
        if reveal > 0.0 {
            let sharp = session.create_solid_brush(with_alpha(color, color.a * reveal))?;
            session.draw_text_layout_color(at, layout, &sharp);
        }
        Ok(())
    }
}

/// A script fence without rows: it shows its hint.
fn script_is_empty(rows: &[ScriptRowDraw<'_>]) -> bool {
    rows.iter().all(|r| {
        r.hidden
            || !r.container
                && !r.separator
                && r.image.is_none()
                && r.cells.is_empty()
                && r.text.trim().is_empty()
                && r.todo.is_none()
                && r.icon.is_none()
                && r.spans.is_empty()
                && r.chart.is_none()
                && r.canvas.is_none()
                && r.line.is_none()
    })
}

/// How far the plate of row or cell `at` has faded in (0 to 1), from the fades `hover` lists.
fn fade_of(hover: &[((usize, usize), f32)], at: (usize, usize)) -> f32 {
    hover
        .iter()
        .find(|(k, _)| *k == at)
        .map_or(0.0, |(_, a)| a.clamp(0.0, 1.0))
}

/// A to-do's check box as the pointer has it: at rest, under the pointer, or held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TodoBoxState {
    Rest,
    Hover,
    Pressed,
}

impl TodoBoxState {
    /// The state of a box whose row or cell has faded in by `hot` (0 to 1) and is held or not.
    fn of(hot: f32, held: bool) -> Self {
        match (held, hot >= 0.5) {
            (true, _) => Self::Pressed,
            (false, true) => Self::Hover,
            _ => Self::Rest,
        }
    }

    /// How strong the ring of an open box, its fill and the accent of a ticked one are.
    fn strengths(self) -> (f32, f32, f32) {
        match self {
            Self::Rest => (0.7, 0.0, 1.0),
            Self::Hover => (0.95, 0.08, 0.85),
            Self::Pressed => (0.45, 0.14, 0.7),
        }
    }
}

/// The brushes of a to-do's check box: its ring, the fill under the pointer, the accent fill
/// and the check mark.
struct TodoBrushes {
    ring: Brush,
    fill: Brush,
    accent: Brush,
    check: Brush,
    ink: ColorF,
    accent_color: ColorF,
    theme: Theme,
}

impl TodoBrushes {
    fn new(session: &DrawingSession<'_>, theme: &Theme) -> Result<Self> {
        // A ticked box is filled with the accent in the shade that goes with the text picked
        // for the plate (the light shade was 1.5 : 1 on a light plate in dark mode over a
        // bright wallpaper); the tick is dark on the light shade and white on the dark one.
        let accent = theme.accent_beside_text();
        Ok(Self {
            ring: session.create_solid_brush(with_alpha(theme.text_primary, 0.7))?,
            fill: session.create_solid_brush(ColorF::TRANSPARENT)?,
            accent: session.create_solid_brush(accent)?,
            check: session.create_solid_brush(if theme.text_primary.r > 0.5 {
                ColorF::from_rgba8(0, 0, 0, 0xE6)
            } else {
                ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF)
            })?,
            ink: theme.text_primary,
            accent_color: accent,
            theme: *theme,
        })
    }

    /// The box of a to-do whose first line is at `at` = (left, top) (`line_h` tall), sized for
    /// the text `tt`; returns its rect. As a WinUI CheckBox, the box answers the pointer: under
    /// it an open box fills a little and a ticked one lightens; held, both dim.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        tt: &ToolText,
        session: &DrawingSession<'_>,
        px: Px,
        at: (f32, f32),
        line_h: f32,
        done: bool,
        state: TodoBoxState,
    ) -> Rect {
        let (x, y) = at;
        let edge = tt.box_edge();
        let top = px.snap(y + (line_h - edge) / 2.0);
        let r = Rect::from_xywh(px.snap(x), top, edge, edge);
        let (ring_a, fill_a, accent_a) = state.strengths();
        if done {
            self.accent
                .set_color(with_alpha(self.accent_color, accent_a));
            session.fill_rounded_rect(&RoundedRect::uniform(r, 4.0), &self.accent);
            session.draw_text(CHECK_GLYPH, &tt.glyph, &r, &self.check);
        } else {
            if fill_a > 0.0 {
                self.fill.set_color(with_alpha(self.ink, fill_a));
                session.fill_rounded_rect(&RoundedRect::uniform(r, 4.0), &self.fill);
            }
            self.ring.set_color(with_alpha(self.ink, ring_a));
            session.draw_rounded_rect(&px.ring(r, 4.0), &self.ring, px.hair());
        }
        r
    }

    /// The box of a cell in the place of [`Self::draw`]'s: a check box, a radio button or a
    /// colour's swatch, as the pointer has it. A radio button answers as the check box does;
    /// a swatch gets Fluent UI's rings inside its edge, the accent and a thin one that sets
    /// it off from the colour.
    fn draw_mark(
        &self,
        tt: &ToolText,
        session: &DrawingSession<'_>,
        px: Px,
        at: (f32, f32),
        line_h: f32,
        (done, mark, state): (bool, CellMark, TodoBoxState),
    ) {
        let edge = tt.box_edge();
        let top = px.snap(at.1 + (line_h - edge) / 2.0);
        let r = Rect::from_xywh(px.snap(at.0), top, edge, edge);
        let centre = Vector2::new(r.left + edge / 2.0, r.top + edge / 2.0);
        let (ring_a, fill_a, accent_a) = state.strengths();
        match mark {
            CellMark::Check => {
                self.draw(tt, session, px, at, line_h, done, state);
            }
            CellMark::Radio if done => {
                self.accent
                    .set_color(with_alpha(self.accent_color, accent_a));
                session.fill_ellipse(&Ellipse::circle(centre, edge / 2.0), &self.accent);
                session.fill_ellipse(&Ellipse::circle(centre, edge / 5.0), &self.check);
            }
            CellMark::Radio => {
                if fill_a > 0.0 {
                    self.fill.set_color(with_alpha(self.ink, fill_a));
                    session.fill_ellipse(&Ellipse::circle(centre, edge / 2.0), &self.fill);
                }
                self.ring.set_color(with_alpha(self.ink, ring_a));
                let ring = Ellipse::circle(centre, (edge - px.hair()) / 2.0);
                session.draw_ellipse(&ring, &self.ring, px.hair());
            }
            CellMark::Switch { disabled } => {
                let [w, h] = look::TOGGLE_SWITCH_SIZE.map(|v| (v * tt.k).round());
                let top = px.snap(at.1 + (line_h - h) / 2.0);
                let track = Rect::from_xywh(px.snap(at.0), top, w, h);
                let state = (!disabled).then_some(state);
                let (fill, edge, knob, size) = controls::switch_look(&self.theme, done, state);
                self.fill.set_color(fill);
                session.fill_rounded_rect(&RoundedRect::uniform(track, h / 2.0), &self.fill);
                if let Some(edge) = edge {
                    self.ring.set_color(edge);
                    session.draw_rounded_rect(&px.ring(track, h / 2.0), &self.ring, px.hair());
                }
                // The knob stands in the middle of the track's first or last square; held, it
                // is wider and stands a little off the track's end.
                let [kw, kh] = size.map(|v| v * tt.k);
                let off = match state {
                    Some(TodoBoxState::Pressed) => {
                        look::TOGGLE_SWITCH_KNOB_HELD_MARGIN * tt.k + kw / 2.0
                    }
                    _ => h / 2.0,
                };
                let mid = if done {
                    track.right - off
                } else {
                    track.left + off
                };
                let spot = Rect::from_xywh(mid - kw / 2.0, top + (h - kh) / 2.0, kw, kh);
                self.fill.set_color(knob);
                session.fill_rounded_rect(&RoundedRect::uniform(spot, kh / 2.0), &self.fill);
            }
            CellMark::Swatch(color) => {
                // A swatch in the colour, a square with round corners, in a neutral hairline
                // (a white one shows on a white plate).
                let wide = (look::COLOR_SWATCH_SIZE * tt.k).round();
                let top = px.snap(at.1 + (line_h - wide) / 2.0);
                let square = Rect::from_xywh(px.snap(at.0), top, wide, wide);
                let corner = (look::BORDER_RADIUS_MEDIUM * tt.k).round();
                self.fill.set_color(color);
                session.fill_rounded_rect(&RoundedRect::uniform(square, corner), &self.fill);
                let light_text = self.ink.r > 0.5;
                // A ring from `from` to `to` DIPs inside the square's edge.
                let ring = |from: f32, to: f32, color: ColorF| {
                    let (mid, wide) = ((from + to) / 2.0, to - from);
                    let on = Rect {
                        left: square.left + mid,
                        top: square.top + mid,
                        right: square.right - mid,
                        bottom: square.bottom - mid,
                    };
                    self.ring.set_color(color);
                    let round = RoundedRect::uniform(on, (corner - mid).max(0.0));
                    session.draw_rounded_rect(&round, &self.ring, wide);
                };
                let widths = match state {
                    TodoBoxState::Rest => None,
                    TodoBoxState::Hover => {
                        Some((look::STROKE_WIDTH_THICK, look::STROKE_WIDTH_THICKER))
                    }
                    TodoBoxState::Pressed => {
                        Some((look::STROKE_WIDTH_THICKER, look::STROKE_WIDTH_THICKEST))
                    }
                };
                match widths {
                    Some((brand, focus)) => {
                        ring(0.0, brand, self.accent_color);
                        ring(brand, focus, look::COLOR_STROKE_FOCUS1.of(light_text));
                    }
                    None => {
                        self.ring
                            .set_color(look::COLOR_NEUTRAL_STROKE1.of(light_text));
                        session.draw_rounded_rect(&px.ring(square, corner), &self.ring, px.hair());
                    }
                }
            }
        }
    }
}

impl FenceChrome {
    /// 时钟与日期: the time's and the date's text size in DIPs for a content area `width` ×
    /// `height` DIPs showing `time` and `date`. A new clock's area shows them at 40 and 14;
    /// another area scales both by its height, at most as far as the wider of the two lines
    /// still fits the width, from 0.6 to 4 times (the date never under 11). The time size is
    /// whole DIPs, so the text keeps its size while the strings change by a digit, and never
    /// more than the width has room for: rounded up past that, the line the width was fitted
    /// to would be a hair too wide, and a long date that has room would give way to the short
    /// one.
    pub fn clock_text_sizes(&self, width: f32, height: f32, time: &str, date: &str) -> (f32, f32) {
        let w = (width - 2.0 * CLOCK_FIT_PAD_X).max(1.0);
        let need = crate::text::measure_width(time, &self.clock_time_format)
            .max(crate::text::measure_width(date, &self.clock_date_format))
            .max(1.0);
        let (by_height, by_width) = (height / CLOCK_BASE_H, w / need);
        let k = by_height
            .min(by_width)
            .clamp(CLOCK_SCALE_MIN, CLOCK_SCALE_MAX);
        let time = (CLOCK_TIME_DIP * k)
            .round()
            .min((CLOCK_TIME_DIP * by_width).floor())
            .max((CLOCK_TIME_DIP * CLOCK_SCALE_MIN).round());
        let date = (CLOCK_DATE_DIP * time / CLOCK_TIME_DIP).max(CLOCK_DATE_MIN_DIP);
        (time, date)
    }

    /// 时钟与日期: the time a clock area `width` × `height` DIPs has room for at the size
    /// [`Self::clock_text_sizes`] gives: `time`, else the first of `shorter` that fits (the
    /// same time without its seconds, then without its AM / PM marker too; empty ones are
    /// passed over), else the last of them. A clock at its smallest size in a narrow fence
    /// falls back to these. The second value names the choice for the log.
    pub fn clock_time<'a>(
        &self,
        width: f32,
        height: f32,
        time: &'a str,
        shorter: &[&'a str],
        date: &str,
    ) -> (&'a str, &'static str) {
        let w = (width - 2.0 * CLOCK_FIT_PAD_X).max(1.0);
        let fits = |text: &str| {
            let (time_dip, _) = self.clock_text_sizes(width, height, text, date);
            crate::text::measure_width(text, &self.clock_time_format) * time_dip / CLOCK_TIME_DIP
                <= w
        };
        if fits(time) {
            return (time, "full");
        }
        let mut last = None;
        for text in shorter.iter().copied() {
            if text.is_empty() || text == time {
                continue;
            }
            last = Some(text);
            if fits(text) {
                break;
            }
        }
        last.map_or((time, "full"), |text| (text, "short"))
    }

    /// 时钟与日期: the date line a clock area `width` × `height` DIPs has room for on one
    /// line at the size [`Self::clock_text_sizes`] gives: `long`, else `short` (no year, the
    /// short weekday), else none. Without a short date the long one stays. The second value
    /// names the choice for the log.
    pub fn clock_date<'a>(
        &self,
        width: f32,
        height: f32,
        time: &str,
        long: &'a str,
        short: &'a str,
    ) -> (&'a str, &'static str) {
        let (_, date_dip) = self.clock_text_sizes(width, height, time, long);
        let w = (width - 2.0 * CLOCK_FIT_PAD_X).max(1.0);
        let fits = |text: &str| {
            crate::text::measure_width(text, &self.clock_date_format) * date_dip / CLOCK_DATE_DIP
                <= w
        };
        if short.is_empty() || fits(long) {
            (long, "long")
        } else if fits(short) {
            (short, "short")
        } else {
            ("", "none")
        }
    }

    /// 时钟与日期: `time` large at the top left, `shown_date` (see [`Self::clock_date`])
    /// under it in the secondary colour, at the sizes [`Self::clock_text_sizes`] gives for the
    /// area and the long `date`. Returns those sizes.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_clock(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        width: f32,
        height: f32,
        time: &str,
        date: &str,
        shown_date: &str,
    ) -> Result<(f32, f32)> {
        session.clear(ColorF::TRANSPARENT);
        let (time_dip, date_dip) = self.clock_text_sizes(width, height, time, date);
        {
            let mut kept = self.clock_fonts.borrow_mut();
            match kept
                .iter()
                .position(|f| f.time == time_dip && f.date == date_dip)
            {
                Some(i) => {
                    let fonts = kept.remove(i);
                    kept.insert(0, fonts);
                }
                None => {
                    tracing::debug!(
                        time_dip,
                        date_dip,
                        kept = kept.len(),
                        "clock fonts made for a new size"
                    );
                    let fonts = ClockFonts {
                        time: time_dip,
                        date: date_dip,
                        time_format: Self::build_tool_format(
                            font_display(),
                            time_dip,
                            FontWeight(300),
                            false,
                        )?,
                        date_format: Self::build_tool_format(
                            font_text(),
                            date_dip,
                            FontWeight::NORMAL,
                            true,
                        )?,
                    };
                    kept.insert(0, fonts);
                    kept.truncate(8);
                }
            }
        }
        let fonts = self.clock_fonts.borrow();
        let Some(fonts) = fonts.first() else {
            return Ok((time_dip, date_dip));
        };
        let primary = session.create_solid_brush(theme.text_primary)?;
        let secondary = session.create_solid_brush(theme.text_secondary)?;
        // As wide as the sizes were fitted to, from the texts' left edge.
        let w = (width - 2.0 * CLOCK_FIT_PAD_X).max(1.0);
        let halo = ToolEdge::of(theme, None);
        let layout = TextLayout::new(time, &fonts.time_format, w, f32::MAX)?;
        let time_h = layout.metrics().height;
        let time_at = Vector2::new(NOTE_PAD_X, 0.0);
        if let Some(halo) = halo {
            self.draw_edge(session, halo, &layout, time, &fonts.time_format, time_at);
        }
        session.draw_text_layout(time_at, &layout, &primary);
        let top = time_h + 2.0 * time_dip / CLOCK_TIME_DIP;
        if let Some(halo) = halo {
            let date_layout =
                TextLayout::new(shown_date, &fonts.date_format, w, (height - top).max(0.0))?;
            let (format, at) = (&fonts.date_format, Vector2::new(NOTE_PAD_X, top));
            self.draw_edge(session, halo, &date_layout, shown_date, format, at);
        }
        session.draw_text(
            shown_date,
            &fonts.date_format,
            &Rect::from_xywh(NOTE_PAD_X, top, w, (height - top).max(0.0)),
            &secondary,
        );
        Ok((time_dip, date_dip))
    }

    /// One icon cell: state layers, icon box and label. `unfold` = (full name, line count):
    /// the label grows to that many lines and the state pill grows with it (Windows desktop
    /// focused-icon behaviour); the content surface clips whatever runs past the bottom.
    /// True: the name was not drawn, it waits for its picture (`may_wait`; see
    /// [`Self::draw_cell_name`]).
    #[allow(clippy::too_many_arguments)]
    fn draw_cell(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        bitmaps: &mut BitmapCache,
        state: &StateBrushes,
        px: Px,
        content: &ContentDraw<'_>,
        cell: &ItemCell<'_>,
        label: &Brush,
        label_dim: &Brush,
        unfold: Option<(&str, u32)>,
        may_wait: bool,
    ) -> Result<bool> {
        let alpha = cell.alpha.clamp(0.0, 1.0);
        if alpha <= 0.0 {
            return Ok(false);
        }
        // Without labels nothing unfolds: the state pill would stretch into the next row with
        // no text in it.
        let unfold = unfold.filter(|_| content.label_lines > 0);
        let base_lines = content.label_lines as f32;
        let lines = unfold.map_or(base_lines, |(_, n)| (n as f32).max(base_lines));
        let extra = (lines - base_lines) * content.line_h;
        let mut rect = Rect::from_xywh(
            cell.x + 2.0,
            cell.y + 2.0,
            cell.w - 4.0,
            cell.h - 4.0 + extra,
        );
        // A cell that reaches into the scrollbar's strip: its plate ends before the thumb (the
        // name does too: a fence that scrolls fits none wider than `ICON_LABEL_SIDE_INSET`).
        rect.right = rect.right.min(content.plates_right).max(rect.left);
        // A cell that fades in shows its state at the same strength: the box of an icon that
        // arrives selected (a pasted copy) used to wait for the end of the fade-in and then
        // stood there in one frame.
        draw_item_state(
            session,
            theme,
            state,
            px,
            rect,
            cell.hover * alpha,
            cell.selection * alpha,
            content.selection_inactive,
            cell.pressed && alpha >= 1.0,
            cell.focused && alpha >= 1.0,
            cell.drop_target * alpha,
        );
        let icon_x = cell.x + (cell.w - content.icon_size) / 2.0;
        let icon_y = cell.y + content.icon_top;
        draw_item_icon(
            session,
            theme,
            state,
            bitmaps,
            cell.icon_key,
            cell.icon,
            cell.failed,
            cell.dimmed,
            alpha,
            cell.icon_alpha,
            icon_x,
            icon_y,
            content.icon_size,
            4.0,
            cell.cloud,
            px,
        )?;
        if content.label_lines == 0 {
            return Ok(false);
        }
        Ok(self.draw_cell_name(
            session, theme, state, content, cell, label, label_dim, unfold, may_wait,
        ))
    }

    /// Makes the shadows the names in view still lack, all in one go.
    fn prepare_name_shadows(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        content: &ContentDraw<'_>,
        height: f32,
    ) {
        let edge = text_edge(theme, theme.text_primary, 1.0, false);
        let Some(mut shadow) = edge.shadow.filter(|_| content.label_lines > 0) else {
            return;
        };
        shadow.moving = content.gliding;
        let fonts = self.label_font.borrow();
        let names = (content.items.iter())
            .filter(|c| c.y + c.h >= 0.0 && c.y <= height && c.full_label.is_none())
            .map(|c| {
                (
                    Cow::Borrowed(c.label),
                    &fonts.format,
                    content.label_rect(c, 0),
                )
            });
        self.prepare_shadows(session, shadow, names);
    }

    /// Makes the shadows `texts` (each with its format and box) still lack, all in one go.
    fn prepare_shadows<'a>(
        &self,
        session: &DrawingSession<'_>,
        shadow: TextShadow,
        texts: impl Iterator<Item = (Cow<'a, str>, &'a TextFormat, Rect)>,
    ) {
        let texts: Vec<_> = texts
            .filter_map(|(text, format, rect)| {
                let layout = self.layout(&text, format, &rect).ok()?;
                Some((layout, text, format, Vector2::new(rect.left, rect.top)))
            })
            .collect();
        let captions: Vec<(NameText<'_>, Vector2)> = (texts.iter())
            .map(|(layout, text, format, at)| {
                let caption = NameText {
                    layout,
                    text,
                    format,
                };
                (caption, *at)
            })
            .collect();
        if let Ok(mut shadows) = self.text_shadows.try_borrow_mut() {
            shadows.prepare(session, &captions, shadow);
        }
    }

    /// The name of an icon cell under its icon (`unfold` as for [`Self::draw_cell`], already
    /// without a fence that shows no names). A name at rest with nothing under it is copied
    /// from its kept picture (`name_pictures`). True: there is no picture yet and `may_wait`,
    /// so nothing was drawn; the caller has the pictures made (`NamePictures::make`) and
    /// calls this again without `may_wait`.
    #[allow(clippy::too_many_arguments)]
    fn draw_cell_name(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        state: &StateBrushes,
        content: &ContentDraw<'_>,
        cell: &ItemCell<'_>,
        label: &Brush,
        label_dim: &Brush,
        unfold: Option<(&str, u32)>,
        may_wait: bool,
    ) -> bool {
        let alpha = cell.alpha.clamp(0.0, 1.0);
        let label_rect = content.label_rect(cell, unfold.map_or(0, |(_, n)| n));
        let text = unfold.map_or(cell.label, |(t, _)| t);
        let resting = if cell.dimmed { label_dim } else { label };
        // A fading cell recolours the scratch brush instead of allocating one per frame.
        let brush = if alpha < 1.0 {
            let c = if cell.dimmed {
                theme.text_secondary
            } else {
                theme.text_primary
            };
            state.a(with_alpha(c, alpha))
        } else {
            resting
        };
        let mut edge = text_edge(theme, theme.text_primary, alpha, false);
        if let Some(shadow) = &mut edge.shadow {
            shadow.moving = content.gliding;
        }
        let fonts = self.label_font.borrow();
        // Nothing under the name (no state plate, no drop wash) and full strength: the picture is
        // the same pixels as the text drawn again.
        let plain = alpha >= 1.0
            && unfold.is_none()
            && cell.hover <= 0.0
            && cell.selection <= 0.0
            && cell.drop_target <= 0.0
            && !cell.pressed
            && !cell.focused
            && content.drop_highlight <= 0.0
            && !content.names_as_text;
        if plain
            && let Ok(layout) = self.layout(text, &fonts.format, &label_rect)
            && let Ok(mut names) = self.name_pictures.try_borrow_mut()
        {
            let ink = if cell.dimmed {
                theme.text_secondary
            } else {
                theme.text_primary
            };
            let name = NameText {
                layout: &layout,
                text,
                format: &fonts.format,
            };
            let origin = Vector2::new(label_rect.left, label_rect.top);
            match names.draw(session, name, origin, ink, edge, may_wait) {
                Drawn::Yes => {
                    if let (Some(shadow), Ok(mut shadows)) =
                        (edge.shadow, self.text_shadows.try_borrow_mut())
                    {
                        shadows.touch(session, name, origin, shadow);
                    }
                    return false;
                }
                Drawn::Waits => return true,
                Drawn::No => {}
            }
        }
        self.draw_caption(session, text, &fonts.format, &label_rect, brush, edge);
        false
    }
}

/// The clickable row under an empty fence's text (a smart fence that needs Everything:
/// 「启动 Everything」).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmptyAction<'a> {
    pub label: &'a str,
    /// The pointer is over it.
    pub hover: bool,
}

/// Height of the empty state's action row and its distance from the text above (DIPs).
const EMPTY_ACTION_H: f32 = 28.0;
const EMPTY_ACTION_GAP: f32 = 8.0;

impl FenceChrome {
    /// Where the action row under the empty-state text is, in the content surface's DIPs:
    /// under `text` as it wraps in a content area `width` x `height` whose first `header_h`
    /// DIPs are the column header. None when the fence is too short to show the row.
    pub fn empty_action_rect(
        &self,
        text: &str,
        label: &str,
        width: f32,
        height: f32,
        header_h: f32,
    ) -> Option<Rect> {
        let avail = (height - header_h).max(0.0);
        let w = (width - 24.0).max(0.0);
        let text_h = TextLayout::new(text, &self.empty_format, w, 1000.0)
            .ok()?
            .metrics()
            .height;
        let label_w = TextLayout::new(label, &self.empty_format, 1000.0, 100.0)
            .ok()?
            .metrics()
            .width;
        let row_w = (label_w + 32.0).min(w);
        let left = 12.0 + (w - row_w) / 2.0;
        let top = header_h + empty_text_top(avail) + text_h + EMPTY_ACTION_GAP;
        (row_w > 0.0 && top + EMPTY_ACTION_H <= height)
            .then(|| Rect::new(left, top, left + row_w, top + EMPTY_ACTION_H))
    }

    /// The action row: an accent-tinted plate (stronger under the pointer) with its label.
    fn draw_empty_action(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        rect: &Rect,
        action: &EmptyAction<'_>,
    ) -> Result<()> {
        let tint = if action.hover { 0.22 } else { 0.14 };
        session.fill_rounded_rect(
            &RoundedRect::uniform(*rect, 4.0),
            &session.create_solid_brush(with_alpha(theme.accent, tint))?,
        );
        // `empty_format` starts its text at the top of the box: one 20 DIP line, centred.
        let line = Rect::new(
            rect.left,
            rect.top + (EMPTY_ACTION_H - 20.0) / 2.0,
            rect.right,
            rect.bottom,
        );
        session.draw_text(
            action.label,
            &self.empty_format,
            &line,
            &session.create_solid_brush(theme.text_primary)?,
        );
        Ok(())
    }
}

/// Top of the empty-state text inside an area `avail` DIPs tall: Explorer places "This folder
/// is empty." in the upper part of the view; very short fences keep it vertically centred
/// (20 DIP = the Body 14 line height).
fn empty_text_top(avail: f32) -> f32 {
    if avail < 96.0 {
        ((avail - 20.0) * 0.5).max(0.0)
    } else {
        avail * 0.24
    }
}

/// Where the text of an empty fence `width` DIPs wide is laid out: left edge and width,
/// centred, 12 DIPs clear of both sides. A text that needs more than one line gets the
/// narrowest box that keeps its number of lines, so the lines come out about equally long
/// (in a fence of 220 DIPs 「このフォルダーが見つかりませ」 / 「ん。」 stood there). The box
/// stays as wide as the longest word that cannot be broken (a run without a space and
/// without Chinese, Japanese or Korean characters), so no word is cut that the whole width
/// keeps in one piece. A text on one line keeps the whole width.
fn balanced_wrap_span(text: &str, format: &TextFormat, width: f32) -> (f32, f32) {
    let full = (width - 24.0).max(0.0);
    let lines = |w: f32| {
        TextLayout::new(text, format, w, 1000.0)
            .map(|l| l.metrics().line_count)
            .unwrap_or(1)
    };
    let n = lines(full);
    if n <= 1 {
        return (12.0, full);
    }
    let word = text
        .split_whitespace()
        .filter(|w| !w.chars().any(|c| c >= '\u{2E80}'))
        .map(|w| crate::text::measure_width(w, format))
        .fold(0.0f32, f32::max);
    // n lines need more than full / n: the text would fit on fewer lines otherwise.
    let (mut lo, mut hi) = ((full / n as f32).max(word), full);
    if lo >= hi || lines(lo) <= n {
        hi = lo.min(full);
    }
    while hi - lo > 1.0 {
        let mid = (lo + hi) / 2.0;
        if lines(mid) <= n {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let w = hi.ceil().min(full);
    (12.0 + (full - w) / 2.0, w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_capture_on_a_clearer_plate_is_one_picture() {
        // 更透明 (0.55) with the plate fully shown: the real-time frame must cover the
        // desktop's own wallpaper behind it, not blend with it into a double image.
        assert_eq!(glass_material_alpha(0.55, 1.0, true), 1.0);
        // A still capture is not the desktop's picture: it keeps the see-through look.
        assert_eq!(glass_material_alpha(0.55, 1.0, false), 0.55);
        // 默认 (1.0) and 更厚实 (1.6) are opaque either way.
        assert_eq!(glass_material_alpha(1.0, 1.0, true), 1.0);
        assert_eq!(glass_material_alpha(1.6, 1.0, true), 1.0);
        // A plate fading in (全透明) keeps its fade, live frame or not.
        assert_eq!(glass_material_alpha(1.0, 0.5, true), 0.5);
        assert_eq!(glass_material_alpha(1.0, 0.5, false), 0.5);
    }

    #[test]
    fn a_live_line_shows_once_on_a_clearer_plate_and_sharper_than_on_the_default_one() {
        use crate::gpu_bindings as b;
        use crate::gpu_glass::{GpuGlass, LIVE_FROST_DIP, LiveGlass, LiveTexture};
        use windows_core::Interface;
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        let (w, h) = (400u32, 200u32);
        // A bright picture with one dark line 4 px wide: the player's frame, and the desktop
        // that is 12 px further on.
        let (frame_x, desktop_x) = (194usize, 206usize);
        let picture = |line: usize| {
            let mut image = Image::solid(w, h, [200, 200, 200]);
            for y in 0..h as usize {
                for x in line..line + 4 {
                    image.bgra[(y * w as usize + x) * 4..][..3].fill(20);
                }
            }
            image
        };
        let frame = picture(frame_x);
        let desc = b::D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: b::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: b::DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            // D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET, as a captured frame.
            BindFlags: 0x28,
            ..Default::default()
        };
        let data = b::D3D11_SUBRESOURCE_DATA {
            pSysMem: frame.bgra.as_ptr().cast(),
            SysMemPitch: w * 4,
            SysMemSlicePitch: 0,
        };
        let device: b::ID3D11Device = gpu.d3d_device().cast().unwrap();
        let mut texture = None;
        // SAFETY: `desc` and `data` describe `frame`, which outlives the call.
        unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }
            .ok()
            .unwrap();
        let texture = texture.unwrap();
        let theme = Theme::dark().with_liquid_glass();
        let sources = Rc::new(vec![crate::MonitorBackdrop::build(
            &picture(desktop_x),
            crate::WallpaperPosition::Stretch,
            0,
            0,
            w as i32,
            h as i32,
            [0; 3],
            theme.acrylic_tint(),
            2,
        )]);
        let chrome = FenceChrome::new().unwrap();
        // The middle row of the plate over the desktop, as one sees it, and its alpha there.
        let row = |opacity: f32, live: bool| {
            let material = RefCell::new(GpuGlass::default());
            let target = gpu.create_render_target(w, h).unwrap();
            let live = live.then_some(LiveGlass {
                texture: LiveTexture {
                    texture: texture.as_raw() as usize,
                    left: 0,
                    top: 0,
                    width: w,
                    height: h,
                },
                frost_sigma: LIVE_FROST_DIP,
                sample: None,
            });
            target
                .draw(|s| {
                    chrome.draw(
                        s,
                        &mut BitmapCache::new(),
                        &theme,
                        1.0,
                        w as f32,
                        h as f32,
                        Backdrop::GpuGlass {
                            material: &material,
                            wallpaper: &sources,
                            rect: [0, 0, w as i32, h as i32],
                            scale: 1.0,
                            live,
                        },
                        "",
                        None,
                        None,
                        None,
                        false,
                        0.0,
                        opacity,
                        &[],
                        None,
                        TitleDeco::default(),
                        TitleState::default(),
                        FenceStyle::default(),
                    )
                })
                .unwrap();
            let (plate, desktop) = (target.read_pixels().unwrap(), picture(desktop_x).bgra);
            let start = (h / 2 * w * 4) as usize;
            let seen = (0..w as usize).map(|x| {
                let i = start + x * 4;
                let a = f32::from(plate[i + 3]) / 255.0;
                f32::from(plate[i + 1]) + f32::from(desktop[i + 1]) * (1.0 - a)
            });
            (seen.collect::<Vec<_>>(), plate[start + 100 * 4 + 3])
        };
        // How much darker than the ground beside it the row is at a line's place.
        let dark = |row: &[f32], line: usize| row[150] - row[line + 2];
        let (clear, clear_alpha) = row(0.55, true);
        let (default, _) = row(1.0, true);
        assert_eq!(clear_alpha, 255, "the frame covers the desktop");
        assert!(dark(&clear, desktop_x) < 3.0, "no second line: {clear:?}");
        let (at_clear, at_default) = (dark(&clear, frame_x), dark(&default, frame_x));
        assert!(
            at_clear > 100.0 && at_clear > 1.5 * at_default,
            "sharper than the default plate: {at_clear} against {at_default}"
        );
        // A still wallpaper goes on showing through.
        let (still, still_alpha) = row(0.55, false);
        assert!((130..160).contains(&still_alpha), "{still_alpha}");
        assert!(dark(&still, desktop_x) > 40.0);
    }

    #[test]
    fn the_text_of_an_empty_fence_breaks_into_lines_of_about_one_length() {
        let chrome = FenceChrome::new().unwrap();
        let f = &chrome.empty_format;
        let lines = |t: &str, w: f32| {
            TextLayout::new(t, f, w, 1000.0)
                .unwrap()
                .metrics()
                .line_count
        };
        // A fence of 220 DIPs: fifteen characters, of which the last one and the full stop
        // stood alone on the second line.
        let text = "このフォルダーが見つかりません。";
        assert_eq!(lines(text, 196.0), 2);
        let (x, w) = balanced_wrap_span(text, f, 220.0);
        assert!(w < 130.0, "two lines of eight and seven characters: {w}");
        assert_eq!(lines(text, w), 2);
        assert!(lines(text, w - 4.0) > 2, "no narrower box keeps two lines");
        assert!((x + w / 2.0 - 110.0).abs() < 0.01, "centred in the fence");
        // English breaks at its spaces, and a text on one line keeps the whole width.
        let en = "This folder cannot be found.";
        let (_, w) = balanced_wrap_span(en, f, 150.0);
        assert_eq!(lines(en, w), 2);
        assert!(w < 126.0);
        assert_eq!(balanced_wrap_span(text, f, 400.0), (12.0, 376.0));
        // The least width: the box stays as wide as the longest word, so a word that the
        // whole width keeps in one piece is not cut.
        let word = crate::text::measure_width("folder", f);
        let (_, w) = balanced_wrap_span("This folder is empty.", f, word + 26.0);
        assert!(w >= word, "the box {w} holds the word {word}");
    }

    #[test]
    fn title_alignment_centres_on_the_fence_and_keeps_clear_of_the_chevron() {
        use pecofence_core::TitleAlign::{Center, Left, Right};
        // A 300 DIP row whose title may use 16..260 (the chevron zone follows).
        assert_eq!(aligned_x(Left, 300.0, 16.0, 260.0, 80.0), 16.0);
        assert_eq!(aligned_x(Center, 300.0, 16.0, 260.0, 80.0), 110.0);
        assert_eq!(aligned_x(Right, 300.0, 16.0, 260.0, 80.0), 180.0);
        // Centring a long title would reach into the chevron zone: it moves left instead.
        assert_eq!(aligned_x(Center, 300.0, 16.0, 260.0, 230.0), 30.0);
        // Wider than the room (the caller ellipsizes): every alignment starts at the left.
        for align in [Left, Center, Right] {
            assert_eq!(aligned_x(align, 300.0, 16.0, 260.0, 400.0), 16.0);
        }
    }

    /// A plain row of a script fence, clickable or not.
    fn script_row(text: &str, clickable: bool) -> ScriptRowDraw<'_> {
        ScriptRowDraw {
            text,
            separator: false,
            todo: None,
            color: None,
            icon: None,
            clickable,
            opens: false,
            size: 1.0,
            bold: false,
            cells: &[],
            image: None,
            hidden: false,
            fit: None,
            spans: &[],
            blur: false,
            progress: None,
            chart: None,
            canvas: None,
            line: None,
            dropdown: false,
            calendar: false,
            clock: false,
            read_only: false,
            edit: None,
            insert: None,
            scroll: None,
            hover: false,
            parent: None,
            container: false,
            key: 0,
            style: None,
            check: false,
        }
    }

    /// What `draw_script` leaves of 3 pinned rows and 40 scrolling ones in a fence `height` DIPs
    /// tall, scrolled by `offset`; the scrollbar callback is told the band too.
    fn script_drawn(
        height: f32,
        offset: f32,
        pinned_rows: usize,
        follow_row: Option<usize>,
    ) -> (ScriptDrawn, Option<ScriptBand>) {
        let names: Vec<String> = (0..43).map(|i| format!("Row {i}")).collect();
        let mut rows: Vec<ScriptRowDraw<'_>> = names.iter().map(|n| script_row(n, true)).collect();
        // The hidden row that splits them: index 3.
        rows[3].hidden = true;
        drawn_scrolled(320.0, height, &rows, pinned_rows, offset, follow_row)
    }

    /// `rows` drawn in a fence `width` x `height` DIPs with `pinned_rows`, scrolled by `offset`
    /// (or to `follow_row`); the band the scrollbar callback was told.
    fn drawn_scrolled(
        width: f32,
        height: f32,
        rows: &[ScriptRowDraw<'_>],
        pinned_rows: usize,
        offset: f32,
        follow_row: Option<usize>,
    ) -> (ScriptDrawn, Option<ScriptBand>) {
        let (drawn, band, _) = drawn_pixels(width, height, rows, pinned_rows, offset, follow_row);
        (drawn, band)
    }

    thread_local! {
        /// The views drawn by this thread's test keep 0.5.6's sizes.
        static OLD_SIZES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// How strong the regions' thumbs show in the views this thread's test draws.
        static THUMBS: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
        /// The row and cell the pointer is on in the views this thread's test draws.
        static HOVER: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
    }

    /// [`drawn_scrolled`], and the pixels drawn (premultiplied BGRA, a pixel a DIP).
    fn drawn_pixels(
        width: f32,
        height: f32,
        rows: &[ScriptRowDraw<'_>],
        pinned_rows: usize,
        offset: f32,
        follow_row: Option<usize>,
    ) -> (ScriptDrawn, Option<ScriptBand>, Vec<u8>) {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        let target = gpu
            .create_render_target(width as u32, height as u32)
            .unwrap();
        let chrome = FenceChrome::new().unwrap();
        let theme = Theme::dark();
        let bitmaps = RefCell::new(crate::bitmaps::BitmapCache::new());
        let seen = std::cell::Cell::new(None);
        let bar = |band: ScriptBand| {
            seen.set(Some(band));
            None
        };
        let scroll = ScriptScroll {
            pinned_rows,
            offset,
            follow_row,
            bar: &bar,
            old_sizes: OLD_SIZES.get(),
            thumbs: THUMBS.get(),
        };
        let hover: Vec<((usize, usize), f32)> =
            HOVER.get().map(|at| (at, 1.0)).into_iter().collect();
        let mut drawn = None;
        target
            .draw(|s| {
                drawn = Some(chrome.draw_script(
                    s, &theme, 1.0, width, height, 1, rows, &hover, None, &bitmaps, "", "", &scroll,
                )?);
                Ok(())
            })
            .unwrap();
        (drawn.unwrap(), seen.get(), target.read_pixels().unwrap())
    }

    /// What the pixel proof of the recorded views rests on (scripts/wintest/pixels-diff.sh),
    /// held against Direct2D without a graphics card, where the proof runs. A fence's rows
    /// are drawn on a surface that DirectComposition puts at one of two places of an atlas
    /// texture of one of several sizes. Rows of normal text are the same pixels at every
    /// place and size, so their pictures are compared by a hash. A row whose text is sized
    /// to the fence is drawn from the text's outlines, and a few of its edge pixels follow
    /// the place and the texture's size: the proof allows such a view one level of 255 in at
    /// most 32 pixels. On a graphics card the test says so and ends.
    #[test]
    fn a_fit_rows_pixels_follow_the_place_and_the_texture_by_one_level_in_a_few_pixels() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        // Microsoft's software adapter (WARP, the Basic Render Driver): PCI vendor 0x1414.
        let software = {
            use crate::gpu_bindings as b;
            use windows_core::Interface;
            let dxgi: b::IDXGIDevice = gpu.d3d_device().cast().unwrap();
            let mut desc = b::DXGI_ADAPTER_DESC::default();
            // SAFETY: plain DXGI queries on a live device; `desc` is a local of the stated type.
            unsafe { dxgi.GetAdapter().unwrap().GetDesc(&mut desc).ok().unwrap() };
            desc.VendorId == 0x1414
        };
        if !software {
            println!("a graphics card draws here: not checked");
            return;
        }
        let chrome = FenceChrome::new().unwrap();
        let theme = Theme::dark();
        let bitmaps = RefCell::new(crate::bitmaps::BitmapCache::new());
        // The fence of legacy-pixels.ps1 at 100 %: its content is 420 x 524.
        let (w, h) = (420usize, 524usize);
        let mut fit = script_row("25:00", false);
        fit.fit = Some("25");
        let big = [script_row("Focus", false), fit, script_row("Start", true)];
        let plain: Vec<ScriptRowDraw<'_>> = [
            "Monday 15 December",
            "The quick brown fox jumps over the lazy dog",
            "0123456789 %",
            "一行中文，后面跟着 English words",
        ]
        .iter()
        .map(|t| script_row(t, false))
        .collect();
        // The atlas sizes seen for that fence on the boxes, and its two places in them.
        let sizes = [
            (864u32, 544u32),
            (864, 576),
            (928, 576),
            (992, 576),
            (1184, 640),
        ];
        let mut pictures: [Vec<Vec<u8>>; 2] = Default::default();
        for (tw, th) in sizes {
            let target = gpu.create_render_target(tw, th).unwrap();
            for ox in [1usize, 423] {
                for (kind, rows) in [&big[..], &plain[..]].into_iter().enumerate() {
                    let bar = |_: ScriptBand| None;
                    let scroll = ScriptScroll {
                        pinned_rows: 0,
                        offset: 0.0,
                        follow_row: None,
                        bar: &bar,
                        old_sizes: false,
                        thumbs: 1.0,
                    };
                    target
                        .draw(|s| {
                            s.clear(ColorF::TRANSPARENT);
                            s.set_transform(&Matrix3x2::translation(ox as f32, 2.0));
                            chrome.draw_script(
                                s,
                                &theme,
                                1.0,
                                w as f32,
                                h as f32,
                                1,
                                rows,
                                &[],
                                None,
                                &bitmaps,
                                "",
                                "",
                                &scroll,
                            )?;
                            s.set_transform(&Matrix3x2::identity());
                            Ok(())
                        })
                        .unwrap();
                    let all = target.read_pixels().unwrap();
                    let mut crop = Vec::with_capacity(w * h * 4);
                    for y in 0..h {
                        let at = ((y + 2) * tw as usize + ox) * 4;
                        crop.extend_from_slice(&all[at..at + w * 4]);
                    }
                    pictures[kind].push(crop);
                }
            }
        }
        let [big, plain] = pictures;
        assert!(
            plain.iter().all(|p| *p == plain[0]),
            "rows of normal text are the same pixels at every place and texture size"
        );
        // Two pictures of the fit row: the pixels that differ and the most levels between them.
        let apart = |a: &[u8], b: &[u8]| {
            let differ = a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a != b);
            let levels = (a.iter().zip(b)).map(|(a, b)| a.abs_diff(*b)).max();
            (differ.count(), levels.unwrap_or(0))
        };
        let mut distinct: Vec<&Vec<u8>> = Vec::new();
        let (mut most, mut levels) = (0, 0);
        for (i, a) in big.iter().enumerate() {
            if !distinct.contains(&a) {
                distinct.push(a);
            }
            for b in &big[i + 1..] {
                let (n, l) = apart(a, b);
                (most, levels) = (most.max(n), levels.max(l));
            }
        }
        println!(
            "the fit row: {} pictures of {}, at most {most} pixels apart, by {levels}",
            distinct.len(),
            big.len()
        );
        assert!(
            levels <= 1 && most <= 32,
            "two pictures of a fit row are {most} pixels apart by up to {levels} levels: \
             more than pixels-diff.sh allows (PIXELS_NEAR)"
        );
    }

    /// A plugin's colour with alpha reaches the pixels: of a row's text, of a cell's text and
    /// of a drawing step. A fill in a form that is not read leaves the step its outline.
    #[test]
    fn a_colour_with_alpha_is_drawn_translucent_in_a_row_a_cell_and_a_drawing() {
        let pixels = |rows: &[ScriptRowDraw<'_>]| drawn_pixels(100.0, 60.0, rows, 0, 0.0, None).2;
        // The most opaque pixel, and the pixel at (x, y) as blue, green, red, alpha.
        let most = |p: &[u8]| p.chunks(4).map(|p| p[3]).max().unwrap_or(0);
        let at = |p: &[u8], x: usize, y: usize| p[(y * 100 + x) * 4..][..4].to_vec();
        let red = |a: u8| Some(ColorF::from_rgba8(255, 0, 0, a));
        // A row's text.
        let row = |a: u8| {
            let mut r = script_row("MMMM", false);
            r.color = red(a);
            r
        };
        let (opaque, half) = (most(&pixels(&[row(255)])), most(&pixels(&[row(128)])));
        assert!(
            opaque > 240 && (100..=135).contains(&half),
            "a row: {opaque} {half}"
        );
        // A cell's text.
        let cell = |a: u8| ScriptCellDraw {
            color: red(a),
            ..text_cell("MMMM", false, false)
        };
        let cells = |a: u8| {
            let cells = [cell(a)];
            let mut r = script_row("", false);
            r.cells = &cells;
            most(&pixels(&[r]))
        };
        let (opaque, half) = (cells(255), cells(128));
        assert!(
            opaque > 240 && (100..=135).contains(&half),
            "a cell: {opaque} {half}"
        );
        // A drawing: a square filled half opaque; the same with a fill that is not read.
        let square = |fill: &str| {
            let step = pecofence_plugin_host::view::Step {
                rect: Some(vec![10.0, 5.0, 30.0, 30.0]),
                fill: Some(fill.to_string()),
                ..Default::default()
            };
            let canvas = Canvas {
                height: 40.0,
                draw: vec![step],
                ..Canvas::default()
            };
            let mut r = script_row("", false);
            r.canvas = Some((&canvas, &[]));
            let p = pixels(&[r]);
            // The row's top is the first line's (NOTE_PAD_TOP): the square's middle, and its
            // left edge.
            let y = NOTE_PAD_TOP as usize + 20;
            (at(&p, 25, y), at(&p, 10, y))
        };
        let (middle, _) = square("#ff000080");
        assert!(
            (120..=136).contains(&middle[3]) && (120..=136).contains(&middle[2]) && middle[0] == 0,
            "half a red: {middle:?}"
        );
        let (middle, edge) = square("#fff");
        assert!(
            middle[3] == 0 && edge[3] > 100,
            "an outline: {middle:?} {edge:?}"
        );
    }

    /// SVG's groups in a drawing (PecoFence 0.5.7): a group turns its steps, cuts them to its
    /// `clipPath`, measured from the box round what it holds, and fades them as a whole; a step
    /// in a group answers the pointer where it is drawn and inside the group's clip.
    #[test]
    fn a_drawings_groups_turn_cut_and_fade_their_steps() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        let chrome = FenceChrome::new().unwrap();
        let theme = Theme::dark();
        let bitmaps = RefCell::new(crate::bitmaps::BitmapCache::new());
        // A canvas as the reader makes it: a group stands before the steps it holds.
        let canvas = |steps: &str| {
            let view = format!(r#"{{"rows":[{{"canvas":{{"height":60,"draw":{steps}}}}}]}}"#);
            let mut view = pecofence_plugin_host::view::parse(&view).unwrap();
            view.rows.remove(0).canvas.unwrap()
        };
        let area = Rect::from_xywh(0.0, 0.0, 100.0, 60.0);
        // The steps on a surface of 100 by 60 pixels: blue, green, red, alpha of each pixel,
        // and the records of the steps that take the pointer.
        let draw = |steps: &str| {
            let canvas = canvas(steps);
            let target = gpu.create_render_target(100, 60).unwrap();
            let mut records = Records::default();
            let own = records.clip(PaintClip {
                rect: area,
                radius: 0.0,
                region: None,
                parent: None,
            });
            target
                .draw(|s| {
                    let to = Some((&mut records, 0, own, None));
                    chrome.draw_canvas(s, &theme, &canvas, &[], area, &bitmaps, to)
                })
                .unwrap();
            (target.read_pixels().unwrap(), records)
        };
        let at = |p: &[u8], x: usize, y: usize| p[(y * 100 + x) * 4..][..4].to_vec();
        // The box round what a group holds is the one a browser measures (getBBox of the same
        // groups in Chromium 159): curves by their extremes, a turned rect, a group in a
        // group, lines without their widths.
        let boxes = [
            (
                r#"[{"circle":[40,30,15]},{"path":"M 10 50 C 20 10, 60 10, 70 50"}]"#,
                [10.0, 15.0, 70.0, 50.0],
            ),
            (
                r#"[{"rect":[0,0,20,10],"transform":"rotate(45 10 5)"}]"#,
                [-0.6066, -5.6066, 20.6066, 15.6066],
            ),
            (
                r#"[{"g":[{"ellipse":[50,30,30,10],"transform":"translate(5 5) scale(0.5)"}],"transform":"translate(10 0)"},
                    {"polygon":"0,40 20,0 40,40"}]"#,
                [0.0, 0.0, 55.0, 40.0],
            ),
            (
                r#"[{"line":[5,40,25,10],"width":6},{"polyline":"30,5 50,25 70,5","fill":"none","stroke":"red"}]"#,
                [5.0, 5.0, 70.0, 40.0],
            ),
        ];
        let rig = gpu.create_render_target(8, 8).unwrap();
        for (steps, want) in boxes {
            let canvas = canvas(steps);
            let mut got = None;
            rig.draw(|s| {
                got = chrome.group_box(s, &canvas.draw);
                Ok(())
            })
            .unwrap();
            let b = got.expect("a box");
            let near = [b.x0, b.y0, b.x1, b.y1]
                .iter()
                .zip(want)
                .all(|(a, w)| (a - w).abs() < 0.06);
            assert!(near, "{steps}: {b:?}, a browser has {want:?}");
        }
        // A clip is measured from that box: the rect from 20,10 to 80,50 cut to a circle of
        // radius 20 about its middle, and to its left half.
        let (p, _) = draw(
            r##"[{"g":[{"rect":[20,10,60,40],"fill":"#ff0000"}],"clipPath":"circle(20px at 50% 50%)"}]"##,
        );
        let red = |p: &[u8], x, y| at(p, x, y)[2] > 200 && at(p, x, y)[3] > 200;
        assert!(
            red(&p, 50, 30) && red(&p, 50, 12) && red(&p, 32, 30),
            "inside the circle"
        );
        assert!(
            !red(&p, 24, 14) && !red(&p, 76, 46) && !red(&p, 28, 30),
            "outside it"
        );
        let (p, _) = draw(
            r##"[{"g":[{"rect":[20,10,60,40],"fill":"#ff0000"}],"clipPath":"inset(0 50% 0 0)"}]"##,
        );
        assert!(red(&p, 30, 30) && red(&p, 48, 30) && !red(&p, 52, 30) && !red(&p, 70, 30));
        // A group's transform moves all it holds, a step's own transform on top of it, and a
        // group in a group adds its own.
        let (p, _) = draw(
            r##"[{"g":[{"rect":[0,0,10,10],"fill":"#ff0000"},
                      {"rect":[0,0,10,10],"fill":"#ff0000","transform":"translate(0 20)"},
                      {"g":[{"rect":[0,0,10,10],"fill":"#ff0000"}],"transform":"translate(20 40)"}],
                 "transform":"translate(50 0)"},
                {"rect":[0,50,10,10],"fill":"#ff0000"}]"##,
        );
        assert!(
            red(&p, 55, 5) && red(&p, 55, 25) && red(&p, 75, 45),
            "moved"
        );
        assert!(
            !red(&p, 5, 5) && !red(&p, 25, 45) && !red(&p, 55, 45),
            "not where it was"
        );
        // After the group the canvas' own units are back.
        assert!(red(&p, 5, 55) && !red(&p, 55, 55));
        // A faded group fades as a whole: where its two squares overlap it is as strong as
        // where they do not.
        let (p, _) = draw(
            r##"[{"g":[{"rect":[10,10,40,40],"fill":"#ff0000"},{"rect":[30,10,40,40],"fill":"#ff0000"}],
                 "opacity":0.5}]"##,
        );
        let (one, both) = (at(&p, 20, 30), at(&p, 40, 30));
        assert!(
            (118..=138).contains(&one[3]) && one[3].abs_diff(both[3]) <= 2,
            "{one:?} {both:?}"
        );
        // A step with an id in a group that is moved and cut to its left half: it answers in
        // the half that shows, where it is drawn.
        let (_, records) = draw(
            r##"[{"g":[{"circle":[0,0,15],"fill":"#808000","id":"in"}],
                 "transform":"translate(60 30)","clipPath":"inset(0 50% 0 0)"}]"##,
        );
        assert_eq!(
            records.at(52.0, 30.0).map(|i| records.items[i].part),
            Some(Part::Shape(1))
        );
        assert_eq!(records.at(68.0, 30.0), None, "the half that is cut");
        assert_eq!(
            records.at(5.0, 5.0),
            None,
            "where it stood before the group moved it"
        );
    }

    /// SVG's shapes, line ends, dashes and anchored text of a drawing reach the pixels, and a
    /// drawing drawn again builds nothing.
    #[test]
    fn a_drawing_has_the_shapes_dashes_and_anchored_text_of_svg() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        let chrome = FenceChrome::new().unwrap();
        let theme = Theme::dark();
        let bitmaps = RefCell::new(crate::bitmaps::BitmapCache::new());
        // The steps drawn twice on a surface of 100 by 60 pixels: the pixels (blue, green, red,
        // alpha) and how much the second drawing built.
        let draw = |steps: serde_json::Value| {
            let canvas = Canvas {
                height: 60.0,
                draw: serde_json::from_value(steps).unwrap(),
                ..Canvas::default()
            };
            let target = gpu.create_render_target(100, 60).unwrap();
            let area = Rect::from_xywh(0.0, 0.0, 100.0, 60.0);
            let mut again = 0;
            target
                .draw(|s| {
                    chrome.draw_canvas(s, &theme, &canvas, &[], area, &bitmaps, None)?;
                    let built = chrome.canvas_built();
                    s.clear(ColorF::from_rgba8(0, 0, 0, 0));
                    chrome.draw_canvas(s, &theme, &canvas, &[], area, &bitmaps, None)?;
                    again = chrome.canvas_built() - built;
                    Ok(())
                })
                .unwrap();
            (target.read_pixels().unwrap(), again)
        };
        let at = |p: &[u8], x: usize, y: usize| p[(y * 100 + x) * 4..][..4].to_vec();
        let json = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        // A polygon: filled in its colour, no outline; without `fill` in the fence's text
        // colour; with `fill: "none"` and a stroke an outline alone.
        let (p, again) = draw(json(
            r##"[{"polygon":"10,50 30,10 50,50","fill":"#ff0000"},{"polygon":[60,50,80,10,100,50]}]"##,
        ));
        assert_eq!(
            (at(&p, 30, 40), at(&p, 12, 15)[3]),
            (vec![0, 0, 255, 255], 0)
        );
        assert!(
            at(&p, 80, 40)[3] > 240 && at(&p, 80, 40)[0] > 200,
            "the text colour"
        );
        assert_eq!(again, 0, "the second drawing builds nothing");
        let (p, _) = draw(json(
            r##"[{"polygon":"10,50 30,10 50,50","fill":"none","stroke":"#0000ff","strokeWidth":4}]"##,
        ));
        assert_eq!(
            (at(&p, 30, 40)[3], at(&p, 30, 50)),
            (0, vec![255, 0, 0, 255])
        );
        // A path with every command reads; one square inside another is filled through by the
        // nonzero rule and has a hole by the even-odd rule.
        let every = "M0 0 L1 1 H5 V5 C1 1 2 2 3 3 S4 4 5 5 Q1 1 2 2 T3 3 A5 5 0 0 1 9 9 Z \
                     m1 1 l1 1 h1 v1 c1 1 2 2 3 3 s1 1 2 2 q1 1 2 2 t1 1 a5 5 0 1 0 3 3 z";
        let step = |d: &str| pecofence_plugin_host::view::Step {
            path: Some(d.to_string()),
            ..Default::default()
        };
        let rig = gpu.create_render_target(8, 8).unwrap();
        rig.draw(|s| {
            assert!(chrome.canvas_path(s, &step(every), false).is_some());
            assert!(chrome.canvas_path(s, &step("M 0 0 L"), false).is_none());
            Ok(())
        })
        .unwrap();
        let squares = "M 10 10 H 50 V 50 H 10 Z M 20 20 H 40 V 40 H 20 Z";
        let hole = |rule: &str| {
            let steps =
                serde_json::json!([{ "path": squares, "fill": "#00ff00", "fillRule": rule }]);
            let p = draw(steps).0;
            (at(&p, 30, 30)[3], at(&p, 15, 30)[3])
        };
        assert_eq!((hole("nonzero"), hole("evenodd")), ((255, 255), (0, 255)));
        // An ellipse, as wide and as tall as its two radii.
        let p = draw(json(r#"[{"ellipse":[50,30,30,10]}]"#)).0;
        let alpha = |x, y| at(&p, x, y)[3];
        assert!(alpha(50, 30) > 240 && alpha(75, 30) > 240 && alpha(50, 45) == 0);
        // Dashes are in the drawing's units, and the offset moves them toward the start.
        let dashed = |offset: f32| {
            let line = serde_json::json!([{ "line": [10, 30, 90, 30], "width": 4,
                "strokeDasharray": "10 10", "strokeDashoffset": offset }]);
            let p = draw(line).0;
            (at(&p, 15, 30)[3] > 200, at(&p, 25, 30)[3] > 200)
        };
        assert_eq!((dashed(0.0), dashed(10.0)), ((true, false), (false, true)));
        // A dashed circle starts at 3 o'clock and runs clockwise: a dash of a quarter of it
        // covers the lower right.
        let p = draw(json(
            r#"[{"circle":[50,30,20],"width":4,"strokeDasharray":"31.4 1000"}]"#,
        ))
        .0;
        assert!(at(&p, 64, 44)[3] > 200 && at(&p, 64, 16)[3] == 0);
        // A round end reaches half the width past the line's end.
        let end = |cap: &str| {
            let line = serde_json::json!([{ "line": [20, 30, 60, 30], "width": 10, "strokeLinecap": cap }]);
            at(&draw(line).0, 17, 30)[3]
        };
        assert!(end("round") > 200 && end("butt") == 0);
        // A text with its middle at its point: its ink is around the point; without the two
        // fields it hangs from the point.
        let ink = |anchored: bool| {
            let mut text = serde_json::json!({ "text": "MM", "at": [50, 30], "size": 16 });
            if anchored {
                text["textAnchor"] = "middle".into();
                text["dominantBaseline"] = "central".into();
            }
            let p = draw(serde_json::json!([text])).0;
            let inked = (0..6000)
                .filter(|i| p[i * 4 + 3] > 128)
                .map(|i| (i % 100, i / 100));
            let (xs, ys): (Vec<usize>, Vec<usize>) = inked.unzip();
            let mid = |v: &[usize]| (v.iter().min().unwrap() + v.iter().max().unwrap()) / 2;
            (mid(&xs), mid(&ys), *xs.iter().min().unwrap())
        };
        let (x, y, _) = ink(true);
        assert!((47..=53).contains(&x) && (26..=34).contains(&y), "{x} {y}");
        let (_, y, left) = ink(false);
        assert!(left >= 50 && y > 34, "{left} {y}");
    }

    /// CSS gradients in a drawing's fills and behind a container, and SVG's transforms of a
    /// drawing's steps, reach the pixels.
    #[test]
    fn a_gradient_fills_a_shape_and_a_container_and_a_transform_moves_a_step() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        let chrome = FenceChrome::new().unwrap();
        let theme = Theme::dark();
        let bitmaps = RefCell::new(crate::bitmaps::BitmapCache::new());
        // The steps on a surface of 100 by 60 pixels: blue, green, red, alpha of each pixel.
        let draw = |steps: serde_json::Value| {
            let canvas = Canvas {
                height: 60.0,
                draw: serde_json::from_value(steps).unwrap(),
                ..Canvas::default()
            };
            let target = gpu.create_render_target(100, 60).unwrap();
            let area = Rect::from_xywh(0.0, 0.0, 100.0, 60.0);
            (target.draw(|s| chrome.draw_canvas(s, &theme, &canvas, &[], area, &bitmaps, None)))
                .unwrap();
            target.read_pixels().unwrap()
        };
        let at = |p: &[u8], x: usize, y: usize| p[(y * 100 + x) * 4..][..4].to_vec();
        // From red on the left to blue on the right; a fade to transparent stays red.
        let p = draw(serde_json::json!([
            { "rect": [0, 0, 100, 20], "fill": "linear-gradient(90deg, #ff0000, #0000ff)" },
            { "rect": [0, 30, 100, 10], "fill": "linear-gradient(to right, #ff0000, transparent)" },
        ]));
        let (left, middle, right) = (at(&p, 5, 10), at(&p, 50, 10), at(&p, 95, 10));
        assert!(
            left[2] > 220 && left[0] < 40 && right[0] > 220 && right[2] < 40,
            "{left:?} {right:?}"
        );
        assert!(
            (100..160).contains(&middle[0]) && (100..160).contains(&middle[2]),
            "{middle:?}"
        );
        let fade = at(&p, 75, 35);
        assert!(
            (40..90).contains(&fade[3]) && fade[2].abs_diff(fade[3]) < 12 && fade[0] == 0,
            "{fade:?}"
        );
        // A radial gradient: its first colour in the middle, its last at the corner.
        let p = draw(serde_json::json!([
            { "rect": [0, 0, 100, 60], "fill": "radial-gradient(circle, #00ff00, #0000ff)" },
        ]));
        assert!(
            at(&p, 50, 30)[1] > 220 && at(&p, 2, 2)[0] > 200,
            "{:?} {:?}",
            at(&p, 50, 30),
            at(&p, 2, 2)
        );
        // A step moved, a step turned about a point, and two transforms in a row (the first
        // is the outermost: the square is made twice as large, then moved).
        let p = draw(serde_json::json!([
            { "rect": [10, 5, 10, 10], "fill": "#00ff00", "transform": "translate(50 0)" },
            { "rect": [75, 48, 10, 4], "fill": "#00ff00", "transform": "rotate(90 80 50)" },
            { "rect": [0, 0, 5, 5], "fill": "#00ff00", "transform": "translate(10, 30) scale(2)" },
            { "rect": [0, 0, 5, 5], "fill": "#00ff00", "transform": "skewX(30)" },
        ]));
        let on = |x, y| at(&p, x, y)[1] > 200;
        assert!(on(65, 10) && !on(15, 10), "moved");
        assert!(on(80, 53) && !on(76, 49), "turned");
        assert!(
            on(18, 38) && !on(22, 38) && !on(8, 38),
            "scaled, then moved"
        );
        // A transform that is not read leaves the step where it is.
        assert!(on(2, 2));
        // A container with a gradient behind it.
        let blend = css(
            serde_json::json!({ "backgroundImage": "linear-gradient(90deg, #ff0000, #0000ff)", "height": 30 }),
        );
        let rows = [
            container(None, false, Some(&blend)),
            in_container("", false, Some(0), None),
        ];
        let p = drawn_pixels(100.0, 60.0, &rows, 0, 0.0, None).2;
        let y = NOTE_PAD_TOP as usize + 12;
        let (left, right) = (at(&p, 20, y), at(&p, 80, y));
        assert!(
            left[2] > left[0] + 60 && right[0] > right[2] + 60,
            "{left:?} {right:?}"
        );
    }

    /// A row placed by hand that is written first among its container's rows is painted after
    /// them and is the one the pointer finds where it lies over another.
    #[test]
    fn a_row_placed_by_hand_lies_over_the_rows_in_the_flow() {
        let column = css(serde_json::json!({ "flexDirection": "column" }));
        let badge = css(serde_json::json!({ "position": "absolute", "top": 0, "left": 0 }));
        let rows = [
            container(None, false, Some(&column)),
            in_container("3", true, Some(0), Some(&badge)),
            in_container("the first row of the flow", true, Some(0), None),
        ];
        let drawn = drawn_pixels(240.0, 80.0, &rows, 0, 0.0, None).0;
        let of = |row: usize| {
            let at = drawn
                .painted
                .items
                .iter()
                .position(|p| p.row == row)
                .expect("a record");
            (at, drawn.painted.items[at].rect)
        };
        let ((badge_at, over), (flow_at, under)) = (of(1), of(2));
        assert!(badge_at > flow_at, "painted last: {badge_at} {flow_at}");
        // The middle of the badge is inside the first row too: the badge is found there.
        let (x, y) = (
            (over.left + over.right) / 2.0,
            (over.top + over.bottom) / 2.0,
        );
        assert!(x > under.left && x < under.right && y > under.top && y < under.bottom);
        assert_eq!(drawn.painted.at(x, y), Some(badge_at));
    }

    /// A region that scrolls by itself: its rows stand where its content is moved to, what is
    /// outside its box takes no click, its content cannot be moved past its end, and one that
    /// follows stands at its end. A container that hides what overflows it cuts the click too;
    /// one that does not lets it through.
    #[test]
    fn a_region_scrolls_its_rows_and_a_container_cuts_what_it_hides() {
        let column = css(serde_json::json!({ "flexDirection": "column" }));
        let style = |overflow: &str| {
            css(
                serde_json::json!({ "flexDirection": "column", "height": 50, "overflowY": overflow }),
            )
        };
        let lines = ["one", "two", "three", "four", "five", "six"];
        let draw = |overflow: &str, scroll: Option<(f32, bool)>| {
            let inner = style(overflow);
            let mut rows = vec![container(None, false, Some(&column))];
            rows.push(ScriptRowDraw {
                scroll: scroll.map(|(up, follows)| ([0.0, up], follows)),
                ..container(Some(0), false, Some(&inner))
            });
            rows.extend(lines.iter().map(|t| in_container(t, true, Some(1), None)));
            drawn_pixels(200.0, 220.0, &rows, 0, 0.0, None).0
        };
        // The part of row `row`'s area that shows, if any.
        let shown = |d: &ScriptDrawn, row: usize| {
            let at = d.painted.items.iter().position(|p| p.row == row)?;
            d.painted.shown(at)
        };
        // Not moved: the first rows show, the sixth is below the region's 50 DIPs and takes
        // no click; the region can be moved by what does not fit.
        let d = draw("auto", Some((0.0, false)));
        let r = d.regions[0];
        let line = shown(&d, 2).expect("the first row").height();
        assert!(
            (r.row, r.offset) == (1, [0.0, 0.0]) && (r.max[1] - (6.0 * line - 50.0)).abs() < 0.6,
            "{r:?}"
        );
        assert!(shown(&d, 7).is_none() && r.thumb.is_some());
        assert!(r.max[0] == 0.0 && r.thumb_x.is_none() && r.parent.is_none());
        let first_top = shown(&d, 2).unwrap().top;
        assert!((first_top - r.view.top).abs() < 0.6);
        // Moved by two lines: the third row stands at the region's top, the first is gone.
        let d = draw("auto", Some((2.0 * line, false)));
        assert!(shown(&d, 2).is_none());
        assert!(
            (shown(&d, 4).unwrap().top - first_top).abs() < 1.0,
            "{:?}",
            shown(&d, 4)
        );
        // Asked for more than there is: held at the end; a region that follows stands there.
        let end = draw("auto", Some((10_000.0, false))).regions[0];
        let follows = draw("auto", Some((0.0, true))).regions[0];
        let at_end = |r: RegionDrawn| (r.offset[1] - r.max[1]).abs() < 1.0;
        assert!(at_end(end) && at_end(follows));
        let d = draw("auto", Some((0.0, true)));
        assert!((shown(&d, 7).unwrap().bottom - r.view.bottom).abs() < 1.0);
        // `hidden` cuts the sixth row for the pointer and has nothing to scroll; `visible`
        // leaves it whole.
        let d = draw("hidden", None);
        assert!(d.regions.is_empty() && shown(&d, 7).is_none());
        let d = draw("visible", None);
        assert!((shown(&d, 7).expect("the sixth row").height() - line).abs() < 0.6);
    }

    /// A region's thumb shows as strongly as the fence's own scrollbar: with the pointer away
    /// from the fence it is not drawn, and nothing else of the picture changes.
    #[test]
    fn a_regions_thumb_shows_with_the_fences_own_scrollbar() {
        let strip = css(serde_json::json!({ "flexDirection": "row", "overflowX": "auto" }));
        let cell = css(serde_json::json!({ "width": 150, "flexShrink": 0 }));
        let rows = [
            ScriptRowDraw {
                scroll: Some(([0.0, 0.0], false)),
                ..container(None, false, Some(&strip))
            },
            in_container("a", true, Some(0), Some(&cell)),
            in_container("b", true, Some(0), Some(&cell)),
        ];
        let (w, h) = (200usize, 80usize);
        let (drawn, _, shown) = drawn_pixels(w as f32, h as f32, &rows, 0, 0.0, None);
        THUMBS.set(0.0);
        let hidden = drawn_pixels(w as f32, h as f32, &rows, 0, 0.0, None).2;
        THUMBS.set(1.0);
        let thumb = drawn.regions[0]
            .thumb_x
            .expect("a thumb for what does not fit");
        let differ = |x: usize, y: usize| {
            let at = (y * w + x) * 4;
            shown[at..at + 4] != hidden[at..at + 4]
        };
        let cells = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
        let other: Vec<(usize, usize)> = cells.filter(|(x, y)| differ(*x, *y)).collect();
        let inside = |(x, y): &(usize, usize)| {
            let (x, y) = (*x as f32, *y as f32);
            x + 1.0 > thumb.left && x < thumb.right && y + 1.0 > thumb.top && y < thumb.bottom
        };
        assert!(
            !other.is_empty() && other.iter().all(inside),
            "{thumb:?} {other:?}"
        );
    }

    /// A region inside a region, and one that scrolls sideways: the inner one's rows are
    /// moved by both, what the outer one hides of the inner one takes no click, and each has
    /// its thumbs.
    #[test]
    fn a_region_in_a_region_moves_its_rows_by_both_and_one_scrolls_sideways() {
        let outer = css(
            serde_json::json!({ "flexDirection": "column", "height": 60, "overflowY": "auto" }),
        );
        let inner = css(
            serde_json::json!({ "flexDirection": "row", "overflowX": "auto", "flexShrink": 0 }),
        );
        let cell = css(serde_json::json!({ "width": 150, "flexShrink": 0 }));
        let tall = css(serde_json::json!({ "height": 80, "flexShrink": 0 }));
        // 0 the outer region, 1 the inner one, 2 and 3 its two cells, 4 a tall row under it.
        let draw = |up: f32, left: f32| {
            let rows = [
                ScriptRowDraw {
                    scroll: Some(([0.0, up], false)),
                    ..container(None, false, Some(&outer))
                },
                ScriptRowDraw {
                    scroll: Some(([left, 0.0], false)),
                    ..container(Some(0), false, Some(&inner))
                },
                in_container("a", true, Some(1), Some(&cell)),
                in_container("b", true, Some(1), Some(&cell)),
                in_container("under", true, Some(0), Some(&tall)),
            ];
            drawn_pixels(200.0, 220.0, &rows, 0, 0.0, None).0
        };
        let shown = |d: &ScriptDrawn, row: usize| {
            let at = d.painted.items.iter().position(|p| p.row == row)?;
            d.painted.shown(at)
        };
        // Not moved: the first cell shows whole, the second in part (300 of cells in less
        // than 200), and the inner region can move by what does not fit.
        let d = draw(0.0, 0.0);
        let (out, inn) = (d.regions[0], d.regions[1]);
        assert_eq!(
            (out.row, inn.row, out.parent, inn.parent),
            (0, 1, None, Some(0))
        );
        assert!(
            inn.max[0] > 99.0 && inn.max[1] == 0.0 && inn.thumb_x.is_some(),
            "{inn:?}"
        );
        assert!(
            out.max[1] > 30.0 && out.max[0] == 0.0 && out.thumb.is_some(),
            "{out:?}"
        );
        let (a, b) = (shown(&d, 2).unwrap(), shown(&d, 3).unwrap());
        assert!(
            (a.width() - 150.0).abs() < 0.6 && b.width() < 60.0,
            "{a:?} {b:?}"
        );
        // The inner one moved sideways to its end: the first cell shows what is left of it,
        // the second is whole; nothing moved up or down.
        let end = inn.max[0];
        let d = draw(0.0, end);
        let (a2, b2) = (shown(&d, 2).unwrap(), shown(&d, 3).unwrap());
        assert!(
            (a2.width() - (150.0 - end)).abs() < 1.0 && (b2.width() - 150.0).abs() < 1.0,
            "{a2:?} {b2:?}"
        );
        assert!((a2.top - a.top).abs() < 0.6 && (d.regions[1].offset[0] - end).abs() < 1.0);
        // The outer one moved up by 10 as well: the cells stand 10 higher, moved by both.
        let d = draw(10.0, end);
        let b3 = shown(&d, 3).unwrap();
        assert!((b3.left - b2.left).abs() < 0.6, "{b3:?} {b2:?}");
        assert!((d.regions[1].view.top - (inn.view.top - 10.0)).abs() < 1.0);
        // The outer one moved past the inner one: its cells take no click, the row under
        // them shows.
        let d = draw(out.max[1], 0.0);
        assert!(shown(&d, 2).is_none() && shown(&d, 3).is_none() && shown(&d, 4).is_some());
    }

    /// A style as a plugin writes it.
    fn css(json: serde_json::Value) -> pecofence_plugin_host::view::Style {
        serde_json::from_value(json).unwrap()
    }

    /// A row inside the container at `parent` (None: a container itself, or a top-level row).
    fn in_container<'a>(
        text: &'a str,
        clickable: bool,
        parent: Option<usize>,
        style: Option<&'a pecofence_plugin_host::view::Style>,
    ) -> ScriptRowDraw<'a> {
        ScriptRowDraw {
            parent,
            style,
            ..script_row(text, clickable)
        }
    }

    fn container<'a>(
        parent: Option<usize>,
        clickable: bool,
        style: Option<&'a pecofence_plugin_host::view::Style>,
    ) -> ScriptRowDraw<'a> {
        ScriptRowDraw {
            container: true,
            key: 7,
            ..in_container("", clickable, parent, style)
        }
    }

    /// The row whose area holds the point, as the app finds it: the record painted last there.
    fn row_at(drawn: &ScriptDrawn, x: f32, y: f32) -> Option<usize> {
        let at = drawn.painted.at(x, y)?;
        Some(drawn.painted.items[at].row)
    }

    fn area(drawn: &ScriptDrawn, row: usize) -> Rect {
        drawn
            .hits()
            .iter()
            .find(|h| h.0 == row)
            .map(|h| h.2)
            .unwrap()
    }

    #[test]
    fn rows_in_a_column_container_are_their_own_boxes_with_only_the_gap_between_them() {
        // A row's box in a container is its content's: no plate's inset round it. With a gap of
        // 6 the rows stand at the pitch of top-level rows.
        let column = css(serde_json::json!({ "flexDirection": "column", "gap": 6 }));
        let long = "a long text that wraps onto several lines in a fence that is this narrow, as a row does";
        let texts = ["one", long, "three"];
        // And a to-do, a text with a bar under it, pieces of one line and a blurred text.
        let pieces = [
            Span {
                text: "CPU ".into(),
                ..Span::default()
            },
            Span {
                text: "23%".into(),
                bold: true,
                ..Span::default()
            },
        ];
        let more = |parent: Option<usize>| {
            let row = |text: &'static str| in_container(text, true, parent, None);
            [
                ScriptRowDraw {
                    todo: Some(false),
                    ..row("a to-do")
                },
                ScriptRowDraw {
                    progress: Some(0.4),
                    ..row("a bar under it")
                },
                ScriptRowDraw {
                    spans: &pieces,
                    ..row("")
                },
                ScriptRowDraw {
                    blur: true,
                    ..row("a secret")
                },
            ]
        };
        let mut plain = vec![script_row("first", false)];
        plain.extend(texts.iter().map(|t| script_row(t, true)));
        plain.extend(more(None));
        let mut boxed = vec![
            script_row("first", false),
            container(None, false, Some(&column)),
        ];
        boxed.extend(texts.iter().map(|t| in_container(t, true, Some(1), None)));
        boxed.extend(more(Some(1)));
        let (a, _) = drawn_scrolled(300.0, 400.0, &plain, 0, 0.0, None);
        let (b, _) = drawn_scrolled(300.0, 400.0, &boxed, 0, 0.0, None);
        // A top-level row's area is its plate, 6 past its text at the sides and 3 over and
        // under it; the container (a control) stands 2 further under the row before it.
        let further = SCRIPT_CONTROL_GAP;
        for i in 1..=7 {
            let (top, inside) = (area(&a, i), area(&b, i + 1));
            let same = |x: f32, y: f32| (x - y).abs() < 0.01;
            assert!(
                same(top.left + SCRIPT_ROW_PAD_X, inside.left)
                    && same(top.right - SCRIPT_ROW_PAD_X, inside.right),
                "row {i}: {top:?} at top level, {inside:?} in the container"
            );
            assert!(
                same(top.top + SCRIPT_ROW_PAD_Y + further, inside.top)
                    && same(top.bottom - SCRIPT_ROW_PAD_Y + further, inside.bottom),
                "row {i}: {top:?}, {inside:?}"
            );
        }
        assert!((a.band.content + further - b.band.content).abs() < 0.01);
    }

    #[test]
    fn a_plugins_to_do_rows_are_as_tall_as_a_control_and_touch_and_a_script_fences_keep_their_distances()
     {
        let todo = |text: &'static str, check: bool| ScriptRowDraw {
            todo: Some(false),
            check,
            ..script_row(text, true)
        };
        let rows = |check: bool| {
            [
                script_row("first", true),
                todo("a", check),
                todo("b", check),
                todo("c", check),
            ]
        };
        let (plugin, _) = drawn_scrolled(300.0, 400.0, &rows(true), 0, 0.0, None);
        let (script, _) = drawn_scrolled(300.0, 400.0, &rows(false), 0, 0.0, None);
        let near = |x: f32, y: f32| (x - y).abs() < 0.01;
        // A to-do row's area is the row, as tall as a control, and the next one touches it.
        for i in 1..=3 {
            let row = area(&plugin, i);
            assert!(near(row.bottom - row.top, CONTROL_H), "{row:?}");
        }
        for i in 2..=3 {
            let (above, row) = (area(&plugin, i - 1), area(&plugin, i));
            assert!(near(row.top, above.bottom), "{above:?}, {row:?}");
        }
        // The first one is a control under a text row: 8 from the text row's own height.
        let (text, first) = (area(&plugin, 0), area(&plugin, 1));
        let gap = 2.0 * SCRIPT_ROW_PAD_Y + SCRIPT_CONTROL_GAP;
        assert!(
            near(first.top, text.bottom - SCRIPT_ROW_PAD_Y + gap),
            "{text:?}, {first:?}"
        );
        // A script fence's to-do rows are text rows: one after the other, as tall as a row
        // (the first row's area is cut at the content's top edge).
        let step = area(&script, 1).bottom - area(&script, 1).top;
        assert!(step < CONTROL_H, "{step}");
        for i in 2..=3 {
            let (above, row) = (area(&script, i - 1), area(&script, i));
            assert!(
                near(row.top, above.bottom) && near(row.bottom - row.top, step),
                "{above:?}, {row:?}"
            );
        }
    }

    /// A text in a container whose blur a later view turns on shows as a smudge. The boxes of a
    /// container are kept for its content, and a view that only turns a row's blur on has
    /// the same content: the kept box holds the text a blur draws for every text. (It held
    /// it only for a row that was blurred when the box was made, and the row drew nothing.)
    #[test]
    fn a_text_in_a_container_that_a_later_view_blurs_is_drawn_blurred() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        let target = gpu.create_render_target(200, 60).unwrap();
        let (chrome, theme) = (FenceChrome::new().unwrap(), Theme::dark());
        let bitmaps = RefCell::new(crate::bitmaps::BitmapCache::new());
        let column = css(serde_json::json!({ "flexDirection": "column" }));
        let rows = |blur: bool| {
            [
                container(None, false, Some(&column)),
                ScriptRowDraw {
                    blur,
                    ..in_container("a secret text", false, Some(0), None)
                },
            ]
        };
        let draw = |rows: &[ScriptRowDraw<'_>]| {
            let bar = |_: ScriptBand| None;
            let scroll = ScriptScroll {
                pinned_rows: 0,
                offset: 0.0,
                follow_row: None,
                bar: &bar,
                old_sizes: false,
                thumbs: 1.0,
            };
            target
                .draw(|s| {
                    s.clear(ColorF::TRANSPARENT);
                    chrome.draw_script(
                        s,
                        &theme,
                        1.0,
                        200.0,
                        60.0,
                        1,
                        rows,
                        &[],
                        None,
                        &bitmaps,
                        "",
                        "",
                        &scroll,
                    )?;
                    Ok(())
                })
                .unwrap();
            target.read_pixels().unwrap()
        };
        let (sharp, smudge) = (draw(&rows(false)), draw(&rows(true)));
        let most = |pixels: &[u8]| pixels.chunks(4).map(|p| p[3]).max().unwrap();
        // Something is drawn, and it is fainter at its strongest than the sharp text.
        assert!(most(&smudge) > 0, "the blurred text drew nothing");
        assert!(
            most(&smudge) < most(&sharp),
            "{} {}",
            most(&smudge),
            most(&sharp)
        );
    }

    /// A to-do row under the pointer: its box answers (it fills), as a check box, and no
    /// plate lies behind the row, in a plugin's view and in a script fence's.
    #[test]
    fn a_to_do_row_answers_the_pointer_with_its_box_alone() {
        let (w, h) = (200usize, 60usize);
        let changed = |check: bool| {
            let rows = [ScriptRowDraw {
                todo: Some(false),
                check,
                ..script_row("task", true)
            }];
            let rest = drawn_pixels(w as f32, h as f32, &rows, 0, 0.0, None).2;
            HOVER.set(Some((0, 0)));
            let over = drawn_pixels(w as f32, h as f32, &rows, 0, 0.0, None).2;
            HOVER.set(None);
            let differ = |x: usize, y: usize| {
                let at = (y * w + x) * 4;
                rest[at..at + 4] != over[at..at + 4]
            };
            let columns = (0..w).filter(|x| (0..h).any(|y| differ(*x, y)));
            columns.collect::<Vec<usize>>()
        };
        // The box is 16 across and starts at the content's left edge.
        for check in [true, false] {
            let columns = changed(check);
            let (first, last) = (columns[0] as f32, columns[columns.len() - 1] as f32);
            assert!(
                first >= NOTE_PAD_X - 1.0 && last <= NOTE_PAD_X + 17.0,
                "{check} {columns:?}"
            );
        }
    }

    /// A view with 0.5.6's sizes (a plugin that declares less than 0.5.7): a box is its text
    /// with 4 DIPs over and under it whatever its lines, and every row starts 6 under the one
    /// before it, a box too. The rows end higher than with today's sizes.
    #[test]
    fn a_view_with_the_old_sizes_keeps_what_0_5_6_measured() {
        let boxed = |lines: usize| {
            let mut row = script_row("", true);
            row.line = Some(("text", "", lines));
            row
        };
        let rows = [
            script_row("first", true),
            boxed(1),
            boxed(3),
            script_row("last", true),
        ];
        let new = drawn_scrolled(300.0, 400.0, &rows, 0, 0.0, None).0;
        OLD_SIZES.set(true);
        let old = drawn_scrolled(300.0, 400.0, &rows, 0, 0.0, None).0;
        OLD_SIZES.set(false);
        let near = |x: f32, y: f32| (x - y).abs() < 0.01;
        let at = |i: usize| area(&old, i);
        // (A text row's area reaches half the distance to its neighbours; a box's is its frame.)
        let line = at(3).height() - 2.0 * SCRIPT_ROW_PAD_Y;
        let pads = 2.0 * controls::OLD_FIELD_PAD_Y;
        assert!(near(at(1).height(), line + pads), "{:?}", at(1));
        assert!(near(at(2).height(), 3.0 * line + pads), "{:?}", at(2));
        assert!(near(at(1).top, at(0).bottom + SCRIPT_ROW_PAD_Y));
        assert!(near(at(2).top, at(1).bottom + 2.0 * SCRIPT_ROW_PAD_Y));
        assert!(near(at(3).top, at(2).bottom + SCRIPT_ROW_PAD_Y));
        assert!(near(old.rows_end, at(3).bottom - SCRIPT_ROW_PAD_Y));
        assert!(
            old.rows_end < new.rows_end,
            "{} {}",
            old.rows_end,
            new.rows_end
        );
    }

    #[test]
    fn a_containers_areas_are_cut_to_the_boxes_above_and_the_last_painted_is_found_first() {
        let column = css(serde_json::json!({ "flexDirection": "column" }));
        let short = css(serde_json::json!(
            { "height": 40, "flexDirection": "column", "padding": 8, "overflow": "hidden" }
        ));
        let open =
            css(serde_json::json!({ "height": 40, "flexDirection": "column", "padding": 8 }));
        let tall = css(serde_json::json!({ "width": 60, "flexShrink": 0 }));
        let side = css(serde_json::json!({ "flex": 1 }));
        // A card that does not say `overflow: "hidden"` cuts nothing: its text can be clicked
        // as far as it is painted.
        let loose = [
            container(None, false, Some(&column)),
            container(Some(0), true, Some(&open)),
            in_container("aaaa bbbb cccc dddd eeee", true, Some(1), Some(&tall)),
        ];
        let (d, _) = drawn_scrolled(300.0, 400.0, &loose, 0, 0.0, None);
        assert!(area(&d, 2).bottom > area(&d, 1).bottom + 20.0);
        // 0: the top-level column; 1: a card 40 tall with 8 of padding that hides what overflows
        // it; 2: a text of several lines in it, taller than the card; 3: a row under the card;
        // 4: a line of two.
        let rows = [
            container(None, false, Some(&column)),
            container(Some(0), true, Some(&short)),
            in_container("aaaa bbbb cccc dddd eeee", true, Some(1), Some(&tall)),
            in_container("under", true, Some(0), None),
            container(Some(0), false, None),
            in_container("left", true, Some(4), Some(&side)),
            in_container("right", true, Some(4), Some(&side)),
        ];
        let (d, _) = drawn_scrolled(300.0, 400.0, &rows, 0, 0.0, None);
        let (card, text, under) = (area(&d, 1), area(&d, 2), area(&d, 3));
        // The text is taller than the card; what is painted and can be clicked of it ends there.
        assert!((card.bottom - card.top - 40.0).abs() < 0.01, "{card:?}");
        assert!(
            (text.bottom - card.bottom).abs() < 0.01,
            "{text:?} in {card:?}"
        );
        assert!((under.top - card.bottom).abs() < 0.01);
        // In the card: over the text the text is found, beside it the card.
        assert_eq!(row_at(&d, text.left + 5.0, text.top + 5.0), Some(2));
        assert_eq!(row_at(&d, text.right + 20.0, card.top + 20.0), Some(1));
        // Under the card, where the text's lines would be: the row.
        assert_eq!(row_at(&d, text.left + 5.0, under.top + 5.0), Some(3));
        // Two side by side share an edge and no pixel.
        let (left, right) = (area(&d, 5), area(&d, 6));
        assert!((left.right - right.left).abs() < 0.01 && left.left < right.left);
        assert_eq!(row_at(&d, left.right - 0.5, left.top + 5.0), Some(5));
        assert_eq!(row_at(&d, right.left + 0.5, left.top + 5.0), Some(6));
    }

    #[test]
    fn a_container_scrolls_with_the_rows_and_gives_the_wheel_its_stops() {
        // (Its rows a row's pitch apart: the gap of top-level rows of text.)
        let column = css(serde_json::json!({ "flexDirection": "column", "gap": 6 }));
        let names: Vec<String> = (0..30).map(|i| format!("Day {i}")).collect();
        // Two pinned rows, the pane (row 2) and a container of thirty rows under it, a row after.
        let mut rows = vec![
            script_row("pinned", true),
            script_row("pinned too", true),
            script_row("pane", true),
        ];
        rows.push(container(None, false, Some(&column)));
        rows.extend(names.iter().map(|n| in_container(n, true, Some(3), None)));
        rows.push(script_row("after", true));
        let (top, band) = drawn_scrolled(320.0, 300.0, &rows, 2, 0.0, None);
        let band = band.unwrap();
        // The band starts at the pane row and holds the container: 30 rows of 22 and two more.
        let step = top.row_step;
        // (The band ends on a line's top: less than a row more.)
        assert!(
            (band.content - 32.0 * step).abs() < step,
            "{band:?}, a row is {step}"
        );
        // A stop for each row of the container, a row apart, in order.
        let inside: Vec<f32> = top
            .tops
            .iter()
            .copied()
            .filter(|t| *t >= step - 0.5)
            .collect();
        assert!(inside.len() >= 31, "{:?}", top.tops);
        assert!(inside.windows(2).all(|w| w[1] > w[0]));
        assert!((inside[1] - inside[0] - step).abs() < 0.01, "{inside:?}");
        // Scrolled by five rows: the rows of the container moved up by that, the pinned stayed,
        // and only what shows in the band can be clicked.
        let (moved, _) = drawn_scrolled(320.0, 300.0, &rows, 2, 5.0 * step, None);
        assert_eq!(area(&moved, 0), area(&top, 0));
        assert!((area(&moved, 9).top - (area(&top, 9).top - 5.0 * step)).abs() < 0.01);
        assert!(
            moved
                .hits()
                .iter()
                .all(|h| h.0 < 2 || h.2.top >= band.top - 0.01)
        );
        assert!(
            !moved.hits().iter().any(|h| h.0 == 5),
            "a row scrolled out has no area"
        );
        // The row after a follow marker is the whole container: its place is reported.
        let (followed, _) = drawn_scrolled(320.0, 300.0, &rows, 2, 0.0, Some(3));
        let (at, h) = followed.follow.unwrap();
        // (A container is a control: it stands 2 further under the pane row.)
        assert!(
            (at - step - SCRIPT_CONTROL_GAP).abs() < 0.01 && (h - 30.0 * step).abs() < 0.01,
            "{at} {h}"
        );
    }

    #[test]
    fn a_containers_boxes_are_computed_once_for_the_same_content_and_width() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        let target = gpu.create_render_target(300, 300).unwrap();
        let chrome = FenceChrome::new().unwrap();
        let (theme, bitmaps) = (
            Theme::dark(),
            RefCell::new(crate::bitmaps::BitmapCache::new()),
        );
        let wrap = css(serde_json::json!({ "flexWrap": "wrap", "gap": 8 }));
        let card = css(
            serde_json::json!({ "flex": "1 1 120px", "padding": 6, "border": "1px solid ButtonBorder" }),
        );
        let one_line = css(
            serde_json::json!({ "overflow": "hidden", "whiteSpace": "nowrap", "textOverflow": "ellipsis" }),
        );
        let rows = [
            container(None, false, Some(&wrap)),
            in_container(
                "a card's text that is longer than its card",
                true,
                Some(0),
                Some(&card),
            ),
            in_container(
                "a name that does not fit its room at all",
                false,
                Some(0),
                Some(&one_line),
            ),
        ];
        let draw = |width: f32, offset: f32, hover: &[((usize, usize), f32)]| {
            let bar = |_: ScriptBand| None;
            let scroll = ScriptScroll {
                pinned_rows: 0,
                offset,
                follow_row: None,
                bar: &bar,
                old_sizes: false,
                thumbs: 1.0,
            };
            target
                .draw(|s| {
                    chrome.draw_script(
                        s, &theme, 1.0, width, 300.0, 1, &rows, hover, None, &bitmaps, "", "",
                        &scroll,
                    )?;
                    Ok(())
                })
                .unwrap();
            chrome.flex_computed()
        };
        assert_eq!(draw(300.0, 0.0, &[]), 1);
        // A hover frame and a scrolled frame: nothing is computed.
        assert_eq!(draw(300.0, 0.0, &[((1, 0), 0.5)]), 1);
        assert_eq!(draw(300.0, 12.0, &[]), 1);
        // Another width: once more; back at the first: kept.
        assert_eq!(draw(260.0, 0.0, &[]), 2);
        assert_eq!(draw(300.0, 0.0, &[]), 2);
    }

    /// One `FenceChrome` draws every fence. A form of twelve lines (twelve containers, more
    /// than the eight whose boxes were kept before) lays its boxes out once, also while
    /// another fence's view is drawn in between; and what is kept has a bound: of views drawn
    /// one after the other the boxes used longest ago go.
    #[test]
    fn the_boxes_of_every_container_in_view_are_kept_and_the_oldest_go_past_the_bound() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = windows_canvas::GpuDevice::new_or_warp().unwrap();
        let target = gpu.create_render_target(300, 300).unwrap();
        let chrome = FenceChrome::new().unwrap();
        let (theme, bitmaps) = (
            Theme::dark(),
            RefCell::new(crate::bitmaps::BitmapCache::new()),
        );
        let draw = |rows: &[ScriptRowDraw<'_>]| {
            let bar = |_: ScriptBand| None;
            let scroll = ScriptScroll {
                pinned_rows: 0,
                offset: 0.0,
                follow_row: None,
                bar: &bar,
                old_sizes: false,
                thumbs: 1.0,
            };
            target
                .draw(|s| {
                    chrome.draw_script(
                        s,
                        &theme,
                        1.0,
                        300.0,
                        300.0,
                        1,
                        rows,
                        &[],
                        None,
                        &bitmaps,
                        "",
                        "",
                        &scroll,
                    )?;
                    Ok(())
                })
                .unwrap();
            chrome.flex_computed()
        };
        let line = css(serde_json::json!({ "flexDirection": "row", "gap": 6 }));
        // A view of `lines` containers (their keys from `key` on), each a label and a value.
        let labels: Vec<String> = (0..12).map(|i| format!("label {i}")).collect();
        let form = |key: u64, lines: usize| {
            let mut rows = Vec::new();
            for (i, label) in labels.iter().take(lines).enumerate() {
                let at = rows.len();
                rows.push(ScriptRowDraw {
                    key: key + i as u64,
                    ..container(None, false, Some(&line))
                });
                rows.push(in_container(label, false, Some(at), None));
                rows.push(in_container("value", false, Some(at), None));
            }
            rows
        };
        let (twelve, other) = (form(100, 12), form(200, 5));
        assert_eq!(draw(&twelve), 12);
        assert_eq!(draw(&twelve), 12, "the second frame lays out nothing");
        // Another fence's view, and both in turn.
        assert_eq!(draw(&other), 17);
        assert_eq!(draw(&twelve), 17);
        assert_eq!(draw(&other), 17);
        // Nine views of one container of 500 rows each: 4,509 rows of boxes, more than are
        // kept. The latest view's boxes are there, the first one's went.
        let column = css(serde_json::json!({ "flexDirection": "column" }));
        let texts: Vec<String> = (0..500).map(|i| format!("row {i}")).collect();
        let tall = |key: u64| {
            let mut rows = vec![ScriptRowDraw {
                key,
                ..container(None, false, Some(&column))
            }];
            rows.extend(texts.iter().map(|t| in_container(t, false, Some(0), None)));
            rows
        };
        for key in 300..309 {
            assert_eq!(draw(&tall(key)), 18 + (key - 300));
        }
        assert_eq!(draw(&tall(308)), 26);
        assert_eq!(draw(&tall(300)), 27, "the boxes used longest ago went");
    }

    /// A clickable text cell, as a script writes `text | action=x`.
    fn text_cell(text: &str, fill: bool, under: bool) -> ScriptCellDraw<'_> {
        ScriptCellDraw {
            text,
            color: None,
            clickable: true,
            slider: None,
            width: None,
            align: 0.0,
            checked: false,
            bold: false,
            gap: None,
            checkbox: None,
            image: None,
            fill,
            under,
            blur: false,
            hover: false,
            mark: CellMark::Check,
            button: None,
            line: 0.0,
            radius: None,
            glyph: 0.0,
            shape: CellShape::Plain,
        }
    }

    /// A command cell wears its quiet plate at rest, inside the cell's own area; a cell of one
    /// glyph has nothing at rest and a square of at most 28 round it under the pointer.
    #[test]
    fn a_command_cell_has_its_plate_at_rest_and_a_glyph_its_square_under_the_pointer() {
        let (w, h) = (200usize, 60usize);
        let picture = |shape: CellShape, text: &'static str, over: bool| {
            let cells = [
                ScriptCellDraw {
                    shape,
                    ..text_cell(text, false, false)
                },
                ScriptCellDraw {
                    clickable: false,
                    ..text_cell("beside", false, false)
                },
            ];
            let rows = [ScriptRowDraw {
                cells: &cells,
                ..script_row("", false)
            }];
            HOVER.set(over.then_some((0, 0)));
            let (drawn, _, pixels) = drawn_pixels(w as f32, h as f32, &rows, 0, 0.0, None);
            HOVER.set(None);
            let area = drawn.hits().iter().find(|h| h.1 == 0).unwrap().2;
            (area, pixels)
        };
        // The box round the pixels in which two pictures differ.
        let differ = |a: &[u8], b: &[u8]| {
            let at = |x: usize, y: usize| (y * w + x) * 4;
            let cells = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
            let other: Vec<(usize, usize)> = cells
                .filter(|(x, y)| a[at(*x, *y)..at(*x, *y) + 4] != b[at(*x, *y)..at(*x, *y) + 4])
                .collect();
            let xs = other.iter().map(|p| p.0 as f32);
            let ys = other.iter().map(|p| p.1 as f32);
            (!other.is_empty()).then(|| Rect {
                left: xs.clone().fold(f32::MAX, f32::min),
                top: ys.clone().fold(f32::MAX, f32::min),
                right: xs.fold(0.0, f32::max) + 1.0,
                bottom: ys.fold(0.0, f32::max) + 1.0,
            })
        };
        let (area, plain) = picture(CellShape::Plain, "Copy", false);
        let (_, command) = picture(CellShape::Command, "Copy", false);
        let plate = differ(&plain, &command).expect("a command has a plate at rest");
        assert!(
            plate.left >= area.left - 0.5
                && plate.right <= area.right + 0.5
                && plate.top >= area.top
                && plate.bottom <= area.bottom
                && plate.width() > area.width() - 2.0,
            "{plate:?} in {area:?}"
        );
        let (_, plain) = picture(CellShape::Plain, "+", false);
        let (_, rest) = picture(CellShape::Glyph, "+", false);
        let (_, over) = picture(CellShape::Glyph, "+", true);
        assert!(differ(&plain, &rest).is_none());
        let square = differ(&rest, &over).expect("a glyph has a square under the pointer");
        assert!(
            square.width() <= 28.0 && square.height() <= 28.0 && square.width() > 12.0,
            "{square:?}"
        );
    }

    /// A row of cells inside a column container stands where the same row stands at top level:
    /// every cell's area, and where the row after it begins, in a wide fence and in one so
    /// narrow that the cells go on to a second line.
    #[test]
    fn a_row_of_cells_in_a_container_stands_where_a_top_level_one_stands() {
        let column = css(serde_json::json!({ "flexDirection": "column" }));
        let cells = [
            text_cell("Play", false, false),
            text_cell("a longer button", false, false),
            ScriptCellDraw {
                checkbox: Some(true),
                ..text_cell("Check", false, false)
            },
        ];
        let with_slider = [
            text_cell("Vol", false, false),
            ScriptCellDraw {
                slider: Some(0.4),
                ..text_cell("", false, false)
            },
            text_cell("40%", false, false),
        ];
        let mut tall = Vec::new();
        for (width, cells) in [(320.0, &cells), (150.0, &cells), (320.0, &with_slider)] {
            let top = ScriptRowDraw {
                cells,
                ..script_row("", false)
            };
            let flat = [script_row("first", true), top, script_row("after", true)];
            let inner = ScriptRowDraw {
                cells,
                ..in_container("", false, Some(1), None)
            };
            let boxed = [
                script_row("first", true),
                container(None, false, Some(&column)),
                inner,
                script_row("after", true),
            ];
            let (flat, boxed) = (rows_drawn(width, &flat), rows_drawn(width, &boxed));
            // As painted: a plate may reach a DIP out of its container's box, which cuts only
            // where the pointer finds it.
            let part = |drawn: &ScriptDrawn, row: usize, part: Part| {
                let found = (drawn.painted.items.iter()).find(|p| p.row == row && p.part == part);
                found
                    .map(|p| p.rect)
                    .unwrap_or_else(|| panic!("no record of {row}, {part:?}"))
            };
            for c in 0..cells.len() {
                let (a, b) = (
                    part(&flat, 1, Part::Cell(c)),
                    part(&boxed, 2, Part::Cell(c)),
                );
                // (A container is a control: it stands 2 further under the row before it,
                // and so does the row after it.)
                let near = |x: f32, y: f32| (x - y).abs() < 0.01;
                assert!(
                    near(a.left, b.left)
                        && near(a.top + SCRIPT_CONTROL_GAP, b.top)
                        && near(a.right, b.right)
                        && near(a.bottom + SCRIPT_CONTROL_GAP, b.bottom),
                    "width {width}, cell {c}: {a:?} at top level, {b:?} in the container"
                );
            }
            let after = part(&flat, 2, Part::Row).top;
            let after_boxed = part(&boxed, 3, Part::Row).top;
            assert!(
                (after + 2.0 * SCRIPT_CONTROL_GAP - after_boxed).abs() < 0.01,
                "width {width}: {after} {after_boxed}"
            );
            tall.push(after);
        }
        assert!(
            tall[1] > tall[0] + 10.0,
            "the cells wrap in the narrow fence: {tall:?}"
        );
    }

    /// The areas of the clickable cells of one row of `cells` in a fence `width` DIPs wide.
    fn cells_hits(width: f32, cells: &[ScriptCellDraw<'_>]) -> Vec<(usize, usize, Rect)> {
        let mut row = script_row("", false);
        row.cells = cells;
        rows_drawn(width, &[row]).hits()
    }

    /// `rows` drawn in a fence `width` x 400 DIPs.
    fn rows_drawn(width: f32, rows: &[ScriptRowDraw<'_>]) -> ScriptDrawn {
        drawn_scrolled(width, 400.0, rows, 0, 0.0, None).0
    }

    /// A plugin's chart and drawing take the heights it asked for (a drawing the fence's whole
    /// width), a blurred row reports the pointer without being clickable, and a one-line box's
    /// area is its field.
    #[test]
    fn plugin_rows_take_their_heights_and_report_the_pointer() {
        let chart = Chart {
            values: vec![1.0, 3.0, 2.0],
            height: Some(50.0),
            ..Chart::default()
        };
        let canvas = Canvas {
            height: 70.0,
            ..Canvas::default()
        };
        let mut rows = vec![
            script_row("secret", false),
            script_row("", false),
            script_row("", false),
            script_row("", true),
        ];
        rows[0].blur = true;
        rows[0].hover = true;
        rows[1].chart = Some(&chart);
        rows[1].hover = true;
        rows[2].canvas = Some((&canvas, &[]));
        rows[2].hover = true;
        rows[3].line = Some(("", "Type here", 1));
        let hits = rows_drawn(320.0, &rows).hits();
        let size = |i: usize| {
            hits.iter()
                .find(|h| h.0 == i)
                .map(|h| (h.2.width(), h.2.height()))
        };
        assert_eq!(hits.len(), 4, "{hits:?}");
        assert_eq!(size(1), Some((320.0 - 2.0 * NOTE_PAD_X, 50.0)));
        assert_eq!(size(2), Some((320.0, 70.0)));
        let field = hits.iter().find(|h| h.0 == 3).unwrap().2;
        assert_eq!(field.left, NOTE_PAD_X);
        assert!(field.top >= hits.iter().find(|h| h.0 == 2).unwrap().2.bottom);
        // A box of two and of four lines: as tall as its lines in the same frame, whatever its
        // text (a long one is cut off).
        let long = "a long text ".repeat(80);
        let tall = |lines: usize| {
            let mut boxed = script_row("", true);
            boxed.line = Some((&long, "", lines));
            rows_drawn(320.0, &[boxed]).hits()[0].2.height()
        };
        // One line is as tall as a control; more lines stand in a frame of 6 DIPs over
        // them and 7 under them.
        let (one, two, four) = (field.height(), tall(2), tall(4));
        let line = (four - two) / 2.0;
        assert!(
            one == CONTROL_H && two > one && (two - 2.0 * line - 13.0).abs() < 0.5,
            "{one} {two} {four}"
        );
    }

    /// HTML's button: its plate is its cell, as tall as a control, with the text 12 DIPs in
    /// from its sides, starting where a text box's frame starts. A plain button's plate
    /// reaches 7 DIPs past its text and is as tall as a row. A button with an icon alone is
    /// a square.
    #[test]
    fn a_button_is_a_plate_as_tall_as_a_control() {
        let button = [ScriptCellDraw {
            button: Some(ButtonKind::Accent),
            line: CONTROL_H,
            align: 0.5,
            ..text_cell("Save and close", false, false)
        }];
        let plain = [text_cell("Save and close", false, false)];
        let short = [ScriptCellDraw {
            button: Some(ButtonKind::Standard),
            line: CONTROL_H,
            ..text_cell("OK", false, false)
        }];
        let tool = [ScriptCellDraw {
            button: Some(ButtonKind::Quiet),
            line: 32.0,
            ..text_cell("\u{E768}", false, false)
        }];
        let plate = |cells: &[ScriptCellDraw<'_>]| {
            let row = ScriptRowDraw {
                cells,
                ..script_row("", false)
            };
            let drawn = rows_drawn(320.0, &[row]);
            let cell = (drawn.painted.items.iter()).find(|p| p.part == Part::Cell(0));
            cell.map(|p| p.rect).expect("the cell's record")
        };
        let (plain, button) = (plate(&plain), plate(&button));
        assert_eq!((button.left, button.height()), (NOTE_PAD_X, CONTROL_H));
        let text = plain.width() - 14.0;
        assert!(
            (button.width() - text - 24.0).abs() < 0.01 && plain.height() < CONTROL_H,
            "{plain:?} {button:?}"
        );
        // A short label makes a short button: its text and the padding, no least width.
        let (short, tool) = (plate(&short), plate(&tool));
        assert!(
            short.height() == CONTROL_H && short.width() > 24.0 && short.width() < 64.0,
            "{short:?}"
        );
        assert_eq!((tool.width(), tool.height()), (32.0, 32.0));
    }

    #[test]
    fn a_filling_cell_keeps_the_cells_after_it_against_the_right_edge() {
        // An entry: its text, then a column with a button and, under it, another one.
        let cells = [
            text_cell("An entry that is long enough to be cut", true, false),
            text_cell("T", false, false),
            text_cell("P", false, true),
        ];
        let narrow = cells_hits(320.0, &cells);
        let wide = cells_hits(640.0, &cells);
        for (hits, width) in [(&narrow, 320.0), (&wide, 640.0)] {
            assert_eq!(hits.len(), 3, "three clickable cells: {hits:?}");
            let (text, trash, pin) = (hits[0].2, hits[1].2, hits[2].2);
            // The column sits at the right edge (its plate reaches the content's margin).
            assert!(
                (trash.right - (width - NOTE_PAD_X + 7.0)).abs() < 1.5 && pin.right == trash.right,
                "{trash:?} {pin:?} in {width}"
            );
            // The pin is exactly under the trash button, and the text is beside them.
            assert_eq!(pin.left, trash.left);
            assert!(pin.top >= trash.bottom - 0.01, "{trash:?} above {pin:?}");
            assert!(text.right <= trash.left + 0.01 && text.left < trash.left);
        }
        // The text cell is as much wider as the fence is.
        let grown = (wide[0].2.right - wide[0].2.left) - (narrow[0].2.right - narrow[0].2.left);
        assert!((grown - 320.0).abs() < 1.5, "grew by {grown}");
    }

    #[test]
    fn a_filling_picture_cell_is_as_tall_as_asked_and_the_buttons_stay_at_the_right() {
        let image = crate::backdrop::Image {
            width: 4,
            height: 2,
            bgra: vec![255; 4 * 2 * 4],
        };
        let mut picture = text_cell("", true, false);
        picture.image = Some(ScriptImageDraw {
            key: "test-picture",
            image: &image,
            height: 80.0,
        });
        let cells = [
            picture,
            text_cell("T", false, false),
            text_cell("P", false, true),
        ];
        let hits = cells_hits(400.0, &cells);
        assert_eq!(hits.len(), 3, "{hits:?}");
        let (area, trash, pin) = (hits[0].2, hits[1].2, hits[2].2);
        assert!(
            area.bottom - area.top > 80.0,
            "the picture's plate: {area:?}"
        );
        // The two buttons are centred on the picture's height, one above the other.
        assert!(
            trash.top > area.top && pin.bottom < area.bottom,
            "{area:?} {trash:?} {pin:?}"
        );
        assert!(pin.top >= trash.bottom - 0.01);
        assert!(
            (trash.right - (400.0 - NOTE_PAD_X + 7.0)).abs() < 1.5,
            "{trash:?}"
        );
    }

    #[test]
    fn a_script_fence_scrolls_its_rows_under_the_pinned_ones() {
        let (still, seen) = script_drawn(300.0, 0.0, 3, None);
        let band = still.band;
        assert_eq!(seen, Some(band), "the bar is asked for the band drawn");
        assert!(
            band.top > 40.0 && band.top < 120.0,
            "3 rows pinned: {band:?}"
        );
        assert_eq!(band.top + band.height, 300.0);
        assert!(band.content > band.height, "40 rows do not fit: {band:?}");
        // Only what shows can be clicked: the pinned rows, then the band's first rows.
        let rows_at = |d: &ScriptDrawn| d.hits().iter().map(|h| h.0).collect::<Vec<_>>();
        let top_rows = rows_at(&still);
        assert_eq!(&top_rows[..3], &[0, 1, 2]);
        assert!(
            top_rows.contains(&4) && !top_rows.contains(&42),
            "{top_rows:?}"
        );
        for (_, _, r) in &still.hits() {
            assert!(r.bottom <= 300.0, "nothing past the fence's bottom");
        }
        // Scrolled by 200: the pinned rows are where they were, the band's rows moved up.
        let (moved, _) = script_drawn(300.0, 200.0, 3, None);
        assert_eq!(moved.band.top, band.top);
        assert_eq!(
            moved.band.content, band.content,
            "the rows' height is the same"
        );
        let first_pinned = |d: &ScriptDrawn| d.hits().iter().find(|h| h.0 == 0).map(|h| h.2.top);
        assert_eq!(first_pinned(&moved), first_pinned(&still));
        let moved_rows = rows_at(&moved);
        assert!(
            !moved_rows.contains(&4),
            "row 4 scrolled out: {moved_rows:?}"
        );
        assert!(moved_rows.len() > 3);
        for (row, _, r) in moved.hits().iter().filter(|h| h.0 >= 3) {
            assert!(
                r.top >= band.top - 0.01,
                "row {row} under the pinned rows: {r:?}"
            );
        }
    }

    #[test]
    fn a_script_fence_too_short_for_its_pinned_rows_scrolls_everything() {
        let (drawn, _) = script_drawn(140.0, 0.0, 3, None);
        assert_eq!(drawn.band.top, 0.0, "{:?}", drawn.band);
        assert_eq!(drawn.band.height, 140.0);
        // Without a pane, the first row scrolls like the others.
        let (plain, _) = script_drawn(300.0, 0.0, 0, None);
        assert_eq!(plain.band.top, 0.0);
        let (scrolled, _) = script_drawn(300.0, 60.0, 0, None);
        let top_of = |d: &ScriptDrawn| d.hits().iter().find(|h| h.0 == 0).map(|h| h.2.top);
        assert!(top_of(&plain).is_some());
        assert!(top_of(&scrolled).is_none(), "row 0 is 60 DIPs out of sight");
    }

    #[test]
    fn a_script_fence_tells_where_the_followed_row_is() {
        let (drawn, _) = script_drawn(300.0, 0.0, 3, Some(20));
        let (top, height) = drawn.follow.expect("row 20 is drawn");
        assert!(height > 10.0, "{height}");
        // The 17th row of the band (rows 4 to 20), one row's pitch each.
        let pitch = drawn.row_step;
        assert!((top - 16.0 * pitch).abs() < 2.0, "{top} {pitch}");
        // Where the band is scrolled makes no difference: the place is in its rows.
        let (scrolled, _) = script_drawn(300.0, 120.0, 3, Some(20));
        assert!((scrolled.follow.unwrap().0 - top).abs() < 0.01);
        assert_eq!(script_drawn(300.0, 0.0, 3, None).0.follow, None);
    }

    #[test]
    fn stacked_and_standalone_titles_have_identical_metrics() {
        let chrome = FenceChrome::new().unwrap();
        let mut widths = Vec::new();
        for size in 0..=2 {
            for caption in ["文件与文档", "Folder pictures", "资料 Archives 2026"] {
                let single = TextLayout::new(caption, &chrome.title_format(size), 1000.0, 100.0)
                    .unwrap()
                    .metrics();
                let tab = TextLayout::new(caption, &chrome.tab_format(size), 1000.0, 100.0)
                    .unwrap()
                    .metrics();
                assert!((single.width - tab.width).abs() < 0.001);
                assert!((single.height - tab.height).abs() < 0.001);
                for width in [0.0, 2.0, 8.0, 20.0, 80.0] {
                    let text = crate::text::fit_width(caption, &chrome.tab_format(size), width);
                    assert!(
                        crate::text::measure_width(&text, &chrome.tab_format(size))
                            <= width + 0.001
                    );
                }
            }
            widths.push(crate::text::measure_width(
                "文件与文档",
                &chrome.tab_format(size),
            ));
        }
        assert!(widths[0] < widths[1] && widths[1] < widths[2]);
    }

    #[test]
    fn glass_header_controls_follow_the_plate_and_leave_room_for_captions() {
        let theme = Theme::light().with_liquid_glass();
        // 16 DIP plate minus the 4 DIP inset; a 2 DIP row would clamp to its own half height.
        for width in [40.0, 80.0, 160.0] {
            let rect = Rect::from_xywh(8.0, 4.0, width, 28.0);
            assert_eq!(header_control_radius(&theme, rect), 12.0);
        }
        let chevron = TitleDeco::chevron_box(320.0, 36.0);
        assert_eq!(
            header_control_radius(&theme, chevron),
            12.0f32.min(chevron.width().min(chevron.height()) * 0.5)
        );
        assert_eq!(
            header_control_radius(&theme, Rect::from_xywh(0.0, 0.0, 40.0, 2.0)),
            1.0
        );
        assert_eq!(header_count_width(136.0, 1, 16.0, ROLLED_COUNT_W), 0.0);
        assert_eq!(header_count_width(136.0, 2, 16.0, ROLLED_COUNT_W), 0.0);
        assert_eq!(
            header_count_width(400.0, 2, 16.0, ROLLED_COUNT_W),
            ROLLED_COUNT_W
        );
        // Six tabs scroll beside the count instead of shrinking under it.
        assert_eq!(
            header_count_width(320.0, 6, 16.0, ROLLED_COUNT_W),
            ROLLED_COUNT_W
        );
        assert_eq!(header_count_width(200.0, 6, 16.0, ROLLED_COUNT_W), 0.0);
        // A count in words (German, Russian, Spanish) takes its own width and a gap, so it is
        // not drawn over the end of a long name; a short one keeps the 64 DIPs.
        let chrome = FenceChrome::new().unwrap();
        assert_eq!(chrome.rolled_count_room("12 项"), ROLLED_COUNT_W);
        let long = chrome.rolled_count_room("Элементов: 128");
        let text = crate::text::measure_width("Элементов: 128", &chrome.count_format);
        assert!(
            long >= text + 12.0 && long > ROLLED_COUNT_W,
            "{long} for {text}"
        );
        assert_eq!(header_count_width(400.0, 1, 16.0, long), long);
    }

    #[test]
    fn squeezed_tabs_trade_padding_for_their_captions() {
        let chrome = FenceChrome::new().unwrap();
        for theme in [Theme::dark().with_liquid_glass(), Theme::dark()] {
            let full = tab_text_padding(&theme);
            let caption = crate::text::measure_width("游戏", &chrome.tab_format(1));
            // Room to spare: the theme's padding.
            assert_eq!(tab_text_inset(&theme, caption + full + 10.0, caption), full);
            // A crowded strip (a 172 DIP fence with three tabs gives ~37 DIP pills): the
            // padding shrinks so the two characters still fit.
            let squeezed = caption + TAB_TEXT_MIN_PADDING + 1.0;
            assert!(tab_text_inset(&theme, squeezed, caption) < full);
            assert!(chrome.tab_title_fits("游戏", squeezed, 1, (false, false), &theme));
            // Below the minimum padding the caption is elided, never drawn over the edge.
            assert_eq!(
                tab_text_inset(&theme, caption, caption),
                TAB_TEXT_MIN_PADDING
            );
            assert!(!chrome.tab_title_fits("游戏", caption, 1, (false, false), &theme));
            // A folder tab's glyph takes its room from the caption.
            assert!(chrome.tab_title_fits("游戏", squeezed + TAB_ICON_W, 1, (true, false), &theme));
            assert!(!chrome.tab_title_fits("游戏", squeezed, 1, (true, false), &theme));
            // So does the Task View glyph, and both take two slots.
            assert!(!chrome.tab_title_fits("游戏", squeezed + TAB_ICON_W, 1, (true, true), &theme));
            assert!(chrome.tab_title_fits(
                "游戏",
                squeezed + 2.0 * TAB_ICON_W,
                1,
                (true, true),
                &theme
            ));
        }
    }

    #[test]
    fn a_folder_tabs_up_button_is_the_square_around_its_glyph() {
        let chrome = FenceChrome::new().unwrap();
        for theme in [Theme::dark().with_liquid_glass(), Theme::dark()] {
            let caption = crate::text::measure_width("项目", &chrome.tab_format(1));
            let w = caption + TAB_ICON_W + tab_text_padding(&theme);
            let r = chrome.tab_up_box(&theme, 100.0, w, "项目", 1, false, None);
            // The glyph starts the centred group (glyph, then caption) and keeps its slot.
            let glyph_mid = 100.0 + (w - TAB_ICON_W - caption) * 0.5 - 2.0 + TAB_ICON_W * 0.5;
            assert_eq!((r.width(), r.height()), (20.0, 20.0));
            assert!((r.left + 10.0 - glyph_mid).abs() < 0.01);
            assert_eq!(r.top + 10.0, theme.title_height * 0.5);
            assert!(r.left >= 100.0 && r.right <= 100.0 + w);
        }
    }

    /// The Task View glyph of a window bound to virtual desktops follows the folder glyph's slot:
    /// the folder glyph (the up button) stays first, the caption moves one slot on.
    #[test]
    fn the_desktop_glyph_takes_the_slot_after_the_folder_glyph() {
        use pecofence_core::TitleAlign::Left;
        let chrome = FenceChrome::new().unwrap();
        let theme = Theme::dark();
        let caption = crate::text::measure_width("项目", &chrome.tab_format(1));
        let w = caption + 2.0 * TAB_ICON_W + tab_text_padding(&theme);
        let r = chrome.tab_up_box(&theme, 100.0, w, "项目", 1, true, None);
        let glyph_mid = 100.0 + (w - 2.0 * TAB_ICON_W - caption) * 0.5 - 2.0 + TAB_ICON_W * 0.5;
        assert!((r.left + 10.0 - glyph_mid).abs() < 0.01);
        let both = TitleDeco {
            folder_icon: true,
            up_button: false,
            search_glyph: false,
            desktop_icon: true,
            locked: false,
            view: false,
        };
        assert_eq!(both.title_x(), 16.0 + 2.0 * TitleDeco::ICON_W);
        let glyph = chrome.lone_desktop_box("2026", None, None, 1, Left, 300.0, both, 0.0, 36.0);
        assert_eq!(glyph.left, 16.0 + TitleDeco::ICON_W - 2.0);
        let alone = TitleDeco {
            desktop_icon: true,
            locked: false,
            ..TitleDeco::default()
        };
        let glyph = chrome.lone_desktop_box("2026", None, None, 1, Left, 300.0, alone, 0.0, 36.0);
        assert_eq!(
            (glyph.left, alone.title_x()),
            (14.0, 16.0 + TitleDeco::ICON_W)
        );
        // The lone up button keeps its glyph's place with the Task View glyph after it.
        let up = chrome.lone_up_box("2026", None, 1, Left, 300.0, both, 0.0, 36.0);
        assert_eq!(up.left, 14.0);
    }

    /// A long filter text is shortened so the tag leaves the title room; the type chip, the
    /// count and × stay whole.
    #[test]
    fn a_long_filter_text_is_shortened_in_the_tag() {
        let chrome = FenceChrome::new().unwrap();
        let long = (
            "类型：PDF",
            "季度报告 2026 第三季度 预算 草稿 修改版",
            "3 / 31",
        );
        let fit = |w: f32| chrome.filter_tag_fit(w, 36.0, long, None);
        // Wide: all of it, no tooltip needed.
        let wide = fit(1200.0).unwrap();
        assert!(wide.whole(long) && wide.text == long.1, "{wide:?}");
        // Medium: the text shortened, the tag within 60 % of the row.
        let medium = fit(400.0).unwrap();
        assert!(medium.rect.width() <= 400.0 * 0.6 + 1.0, "{medium:?}");
        assert!(
            medium.text.ends_with('…') && medium.text.chars().count() > 1,
            "{medium:?}"
        );
        assert!(medium.count && medium.kind && !medium.whole(long));
        // Narrower: the text goes first, then the count, then the type chip; never past the
        // title's left padding.
        // 200: the type chip stays, the text is gone; 120: the magnifier and × only; 64: none.
        let f200 = fit(200.0).unwrap();
        assert!(f200.kind && f200.text.is_empty(), "{f200:?}");
        let f120 = fit(120.0).unwrap();
        assert!(
            !f120.kind && !f120.count && f120.text.is_empty(),
            "{f120:?}"
        );
        assert_eq!(fit(64.0), None);
        // From wide to narrow the parts only go, in order (text, count, chip).
        let mut last = (true, true, true);
        for w in (60..=1200).rev().step_by(4).map(|w| w as f32) {
            let Some(f) = fit(w) else {
                assert!(w < 100.0, "{w}: no tag");
                continue;
            };
            assert!(f.rect.left >= TAG_LEFT_LIMIT, "{w}: {f:?}");
            assert!(
                f.rect.right <= TitleDeco::chevron_box(w, 36.0).left,
                "{w}: {f:?}"
            );
            let now = (!f.text.is_empty(), f.count, f.kind);
            assert!(
                (!now.0 || now.1) && (!now.1 || now.2),
                "{w}: out of order {f:?}"
            );
            assert!(now <= last, "{w}: a part came back {f:?}");
            last = now;
        }
        // A smart fence's capsule takes its room first.
        let with_capsule = chrome
            .filter_tag_fit(200.0, 36.0, long, Some("200+"))
            .unwrap();
        assert!(
            with_capsule.rect.left >= TAG_LEFT_LIMIT && !with_capsule.kind,
            "{with_capsule:?}"
        );
    }

    /// A rolled title row as wide as its name (`rollUp.compactRolled`) has room for the tag.
    #[test]
    fn a_row_with_room_for_the_tag_shows_all_of_it_and_the_title() {
        use pecofence_core::TitleAlign::Left;
        let chrome = FenceChrome::new().unwrap();
        for tag in [
            ("", "rep", "2 / 11"),
            ("类型：PDF", "季度报告", "3 / 40"),
            ("", "a", ""),
        ] {
            for title in ["Work", "Files and documents"] {
                let deco = TitleDeco::default();
                let row = chrome.lone_title_width(title, None, 1, deco);
                let w = chrome.row_with_tag(row, deco.end_w(), tag);
                let fit = chrome
                    .filter_tag_fit(w - deco.end_w(), 36.0, tag, None)
                    .unwrap();
                assert!(fit.whole(tag), "{title} {tag:?} at {w}: {fit:?}");
                let (_, shown, _) =
                    chrome.lone_title_place(title, None, Some(tag), 1, Left, w, deco, 0.0);
                assert_eq!(shown, title, "{tag:?} at {w}");
            }
        }
    }

    /// Beside a left tab column the tag stands in the row above the content: right of the
    /// column, and at the row's end, where a title row has its chevron.
    #[test]
    fn the_tag_beside_a_left_tab_column_stays_right_of_it() {
        let chrome = FenceChrome::new().unwrap();
        for width in [200.0, 250.0, 560.0, 1200.0] {
            for rail in [96.0, 160.0] {
                let Some(f) = chrome.rail_tag_fit(width, rail, ("", "rep", "2 / 11")) else {
                    assert!(width - rail < 80.0, "{width} with {rail}: no tag");
                    continue;
                };
                assert!(f.rect.left >= rail, "{width} with {rail}: {f:?}");
                assert_eq!(f.rect.right, width - 6.0, "{width} with {rail}: {f:?}");
                let middle = (f.rect.top + f.rect.bottom) / 2.0;
                assert_eq!(
                    middle,
                    RAIL_TOP + RAIL_ROW_H / 2.0,
                    "the first tab's: {f:?}"
                );
            }
        }
        let whole = chrome.rail_tag_fit(560.0, 96.0, ("", "rep", "2 / 11"));
        assert!(whole.unwrap().whole(("", "rep", "2 / 11")));
    }

    /// At the minimum width a fence may be sized to, the title shows the start of its name:
    /// two characters and the ellipsis, never the ellipsis alone; a narrower row loses them.
    #[test]
    fn the_narrowest_title_row_still_shows_two_characters() {
        use pecofence_core::TitleAlign::Left;
        let chrome = FenceChrome::new().unwrap();
        for (title, deco) in [
            ("Files and documents", TitleDeco::default()),
            ("学习资料与工作文档", TitleDeco::default()),
            (
                "下载的文件夹",
                TitleDeco {
                    folder_icon: true,
                    ..TitleDeco::default()
                },
            ),
        ] {
            let w = chrome.lone_title_min_width(title, None, 1, deco);
            let (_, fitted, _) = chrome.lone_title_place(title, None, None, 1, Left, w, deco, 0.0);
            let start: String = title.chars().take(2).collect();
            assert_eq!(fitted, format!("{start}…"), "{title} at {w}");
            let (_, cut, _) =
                chrome.lone_title_place(title, None, None, 1, Left, w - 8.0, deco, 0.0);
            assert!(cut.chars().count() < 3, "{title} at {}: {cut}", w - 8.0);
        }
        // A short name needs only its own width.
        let w = chrome.lone_title_min_width("工作", None, 1, TitleDeco::default());
        let (_, fitted, _) =
            chrome.lone_title_place("工作", None, None, 1, Left, w, TitleDeco::default(), 0.0);
        assert_eq!(fitted, "工作");
        assert!(w < 16.0 + 40.0 + TITLE_RIGHT_RESERVE);
    }

    /// GitHub #185: the three marks of a cloud file are whole pictures at every size a mark is
    /// drawn in (12 DIPs at 100 % to a third of the largest icon at 200 %): nothing in the
    /// corners, the kept one mostly green, the one for "on this PC" white with green, the cloud
    /// white with blue and no green.
    #[test]
    fn the_marks_of_cloud_files_are_whole_pictures_at_every_size() {
        for px in [12u32, 15, 16, 18, 24, 32, 48, 64] {
            let inks = |mark| {
                let img = cloud_mark_image(mark, px);
                assert_eq!((img.width, img.height), (px, px));
                let pixels = img.bgra.as_chunks::<4>().0;
                assert_eq!(pixels.len() as u32, px * px);
                // Colours multiplied by their alpha, and an empty corner.
                assert!(pixels.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])));
                assert_eq!(pixels[0][3], 0, "{mark:?} at {px}");
                let count =
                    |is: fn(&[u8; 4]) -> bool| pixels.iter().filter(|p| is(p)).count() as u32;
                (
                    count(|p| p[1] > p[2].saturating_add(50) && p[1] > p[0].saturating_add(50)),
                    count(|p| p[0] > p[2].saturating_add(60) && p[0] > p[1].saturating_add(30)),
                    count(|p| p[..3].iter().all(|c| *c > 235)),
                )
            };
            let (green, blue, white) = inks(CloudMark::Kept);
            assert!(
                green > px * px / 3 && blue == 0,
                "kept at {px}: {green} {blue} {white}"
            );
            let kept_white = white;
            let (green, blue, white) = inks(CloudMark::Here);
            assert!(
                green > px && blue == 0 && white > px * px / 12 && white > kept_white,
                "here at {px}: {green} {blue} {white}"
            );
            let (green, blue, white) = inks(CloudMark::Online);
            assert!(
                green == 0 && blue > px && white > px * px / 12,
                "online at {px}: {green} {blue} {white}"
            );
        }
    }

    /// The narrowest width counts what sits at the right end of the title row: a smart fence's
    /// count capsule and a locked fence's lock glyph. At that width the name still shows its
    /// first two characters (it showed 「…」 or nothing when they were left out).
    #[test]
    fn the_narrowest_title_row_counts_the_capsule_and_the_lock_glyph() {
        use pecofence_core::TitleAlign::Left;
        let chrome = FenceChrome::new().unwrap();
        let title = "季度报告与工作计划";
        let start: String = title.chars().take(2).collect();
        let plain = TitleDeco::default();
        let locked = TitleDeco {
            locked: true,
            ..plain
        };
        let bare = chrome.lone_title_min_width(title, None, 1, plain);
        for (count, deco) in [(Some("128"), plain), (None, locked), (Some("200+"), locked)] {
            let w = chrome.lone_title_min_width(title, count, 1, deco);
            assert!(w > bare, "{count:?} {deco:?}: {w} <= {bare}");
            let (_, fitted, _) = chrome.lone_title_place(title, count, None, 1, Left, w, deco, 0.0);
            assert_eq!(fitted, format!("{start}…"), "{count:?} {deco:?} at {w}");
            // At the width that left them out, the name was cut to less than that.
            let (_, cut, _) = chrome.lone_title_place(title, count, None, 1, Left, bare, deco, 0.0);
            assert!(
                cut.chars().count() < 3,
                "{count:?} {deco:?} at {bare}: {cut}"
            );
        }
        assert_eq!(
            chrome.lone_title_min_width(title, None, 1, locked),
            bare + TitleDeco::LOCK_W
        );
    }

    /// A fence sized to its narrowest and locked afterwards cannot be widened: the lock glyph
    /// gives way and the name keeps its two characters. With room for both the glyph stays.
    #[test]
    fn the_lock_glyph_gives_way_to_the_name_in_a_fence_too_narrow_for_both() {
        use pecofence_core::TitleAlign::Left;
        let chrome = FenceChrome::new().unwrap();
        let title = "季度报告与工作计划";
        let locked = TitleDeco {
            locked: true,
            ..TitleDeco::default()
        };
        let narrow = chrome.lone_title_min_width(title, None, 1, TitleDeco::default());
        let shown = chrome.lone_deco_in(title, None, 1, narrow, locked);
        assert!(!shown.locked);
        let (_, fitted, _) =
            chrome.lone_title_place(title, None, None, 1, Left, narrow, shown, 0.0);
        assert_eq!(fitted, "季度…");
        // One DIP short of the room for both: still the name alone.
        let both = chrome.lone_title_min_width(title, None, 1, locked);
        assert!(
            !chrome
                .lone_deco_in(title, None, 1, both - 1.0, locked)
                .locked
        );
        assert!(chrome.lone_deco_in(title, None, 1, both, locked).locked);
        assert!(chrome.lone_deco_in(title, None, 1, 300.0, locked).locked);
        // An unlocked fence is never given a glyph.
        assert!(
            !chrome
                .lone_deco_in(title, None, 1, 300.0, TitleDeco::default())
                .locked
        );
    }

    /// A fence of icons keeps the view button's 28 DIP place before the lock glyph's slot (or
    /// the chevron's box) free: the name, a capsule and a filter tag end before it, and the
    /// rolled count takes that place, so the name loses the larger of the two.
    #[test]
    fn a_fence_of_icons_keeps_the_view_buttons_place() {
        use pecofence_core::TitleAlign::Left;
        let chrome = FenceChrome::new().unwrap();
        let chevron = TitleDeco::chevron_box(300.0, 36.0);
        let lock = TitleDeco::lock_box(300.0, 36.0);
        let icons = TitleDeco {
            view: true,
            ..TitleDeco::default()
        };
        let locked = TitleDeco {
            locked: true,
            ..icons
        };
        let long = "A long title that does not fit the row of this fence at all";
        for (deco, right) in [(icons, chevron.left), (locked, lock.left)] {
            let r = deco.view_box(300.0, 36.0);
            assert_eq!((r.right, r.width(), r.height()), (right, 28.0, 28.0));
            assert_eq!(r.top, TitleDeco::up_box(36.0).top);
            let place = |tag, count, reserve| {
                let (x, _, w) =
                    chrome.lone_title_place(long, count, tag, 1, Left, 300.0, deco, reserve);
                x + w
            };
            assert!(place(None, None, 0.0) <= r.left);
            let capsule = chrome.count_capsule_box("128", 300.0 - deco.end_w(), 36.0);
            assert!(capsule.right <= r.left && place(None, Some("128"), 0.0) <= capsule.left);
            let tag = ("", "pdf", "3 / 31");
            let fit = chrome.filter_tag_fit(300.0 - deco.end_w(), 36.0, tag, None);
            let tag_r = fit.unwrap().rect;
            assert!(tag_r.right <= r.left && place(Some(tag), None, 0.0) <= tag_r.left);
            // The rolled count: narrower than the place it costs nothing more, wider the rest.
            assert_eq!(place(None, None, 20.0), place(None, None, 0.0));
            assert_eq!(place(None, None, 64.0), place(None, None, 0.0) - 36.0);
        }
    }

    /// In a fence too narrow for the name's first two characters beside it the view button's
    /// place gives way first, then the lock glyph's.
    #[test]
    fn the_view_buttons_place_gives_way_to_the_name() {
        let chrome = FenceChrome::new().unwrap();
        let title = "季度报告与工作计划";
        let both = TitleDeco {
            locked: true,
            view: true,
            ..TitleDeco::default()
        };
        let bare = chrome.lone_title_min_width(title, None, 1, TitleDeco::default());
        for (width, want) in [
            (bare, (false, false)),
            (bare + 16.0, (true, false)),
            (bare + 43.0, (true, false)),
            (bare + 44.0, (true, true)),
        ] {
            let deco = chrome.lone_deco_in(title, None, 1, width, both);
            assert_eq!((deco.locked, deco.view), want, "{width}");
        }
        // The left tab column: beside its chevron, none in a column too narrow for both.
        let chevron = TitleDeco::rail_chevron_box(120.0, 300.0, 100.0, None);
        let r = TitleDeco::rail_view_box(120.0, 300.0, 100.0, None).unwrap();
        assert_eq!((r.left, r.top), (chevron.right, chevron.top + 2.0));
        assert!(TitleDeco::rail_view_box(96.0, 300.0, 100.0, None).is_some());
        assert!(TitleDeco::rail_view_box(80.0, 300.0, 100.0, None).is_none());
    }

    /// A locked fence keeps the lock glyph's 16 DIP slot before the chevron's box free: the
    /// title, a smart fence's capsule and a filter tag end that much earlier; an unlocked fence
    /// gives its title the room.
    #[test]
    fn a_locked_fence_keeps_the_lock_glyphs_slot_before_the_chevron() {
        use pecofence_core::TitleAlign::Left;
        let chrome = FenceChrome::new().unwrap();
        let chevron = TitleDeco::chevron_box(300.0, 36.0);
        let slot = TitleDeco::lock_box(300.0, 36.0);
        assert_eq!(
            (slot.right, slot.width()),
            (chevron.left, TitleDeco::LOCK_W)
        );
        assert_eq!((slot.top, slot.bottom), (chevron.top, chevron.bottom));
        let locked = TitleDeco {
            locked: true,
            ..TitleDeco::default()
        };
        assert_eq!(TitleDeco::default().lock_w(), 0.0);
        assert_eq!(locked.lock_w(), TitleDeco::LOCK_W);
        let long = "A long title that does not fit the row of this fence at all";
        let (x, _, free_w) =
            chrome.lone_title_place(long, None, None, 1, Left, 300.0, TitleDeco::default(), 0.0);
        let (lx, _, locked_w) =
            chrome.lone_title_place(long, None, None, 1, Left, 300.0, locked, 0.0);
        assert_eq!(x, lx);
        assert_eq!(locked_w, free_w - TitleDeco::LOCK_W);
        assert!(
            lx + locked_w <= slot.left,
            "{lx} + {locked_w} > {}",
            slot.left
        );
        // With a filter tag: the title ends before the tag, the tag before the slot.
        let tag = ("", "pdf", "3 / 31");
        let tag_r = chrome
            .filter_tag_fit(300.0 - TitleDeco::LOCK_W, 36.0, tag, None)
            .unwrap()
            .rect;
        assert!(tag_r.right <= slot.left);
        let (tx, _, tagged_w) =
            chrome.lone_title_place(long, None, Some(tag), 1, Left, 300.0, locked, 0.0);
        assert!(
            tx + tagged_w <= tag_r.left,
            "{tx} + {tagged_w} > {}",
            tag_r.left
        );
        // The column's lock glyph sits before the column's chevron.
        let rail_chevron = TitleDeco::rail_chevron_box(120.0, 300.0, 100.0, None);
        let rail_slot = TitleDeco::rail_lock_box(120.0, 300.0, 100.0, None);
        assert_eq!(rail_slot.right, rail_chevron.left);
        assert_eq!(rail_slot.top, rail_chevron.top);
    }

    #[test]
    fn a_lone_folder_titles_up_button_is_its_glyph() {
        use pecofence_core::TitleAlign::{Left, Right};
        let chrome = FenceChrome::new().unwrap();
        // The glyph keeps its place before the title; no separate button pushes the title.
        let up = TitleDeco {
            folder_icon: true,
            up_button: true,
            search_glyph: false,
            desktop_icon: false,
            locked: false,
            view: false,
        };
        assert_eq!(up.title_x(), 16.0 + TitleDeco::ICON_W);
        let left = chrome.lone_up_box("2026", None, 1, Left, 300.0, up, 0.0, 36.0);
        assert_eq!(
            (left.left, left.top, left.right, left.bottom),
            (14.0, 8.0, 34.0, 28.0)
        );
        // It moves with the title, which keeps clear of the rolled count.
        let right = chrome.lone_up_box("2026", None, 1, Right, 300.0, up, ROLLED_COUNT_W, 36.0);
        assert!(right.left > left.left);
        assert!(right.right <= 300.0 - TITLE_RIGHT_RESERVE - ROLLED_COUNT_W);
        // And of a filter tag, as drawn (one layout for both).
        let tag = ("", "pdf", "3 / 31");
        let tag_r = chrome.filter_tag_fit(300.0, 36.0, tag, None).unwrap().rect;
        let tagged = chrome.lone_up_box("2026", Some(tag), 1, Right, 300.0, up, 0.0, 36.0);
        assert!(tagged.right <= tag_r.left, "{tagged:?} {tag_r:?}");
        // With the glyph hidden, the button stays at the far left.
        let hidden = TitleDeco {
            folder_icon: false,
            up_button: true,
            search_glyph: false,
            desktop_icon: false,
            locked: false,
            view: false,
        };
        assert!(hidden.up_at_left());
        assert_eq!(hidden.title_x(), 16.0 + TitleDeco::UP_W);
    }

    #[test]
    fn left_column_names_stay_aligned_after_a_dot_and_a_folder_glyph() {
        assert_eq!(rail_text_left(false, false, false), 10.0);
        assert_eq!(rail_text_left(true, false, false), 24.0);
        assert_eq!(rail_text_left(false, true, false), 10.0 + TAB_ICON_W);
        assert_eq!(rail_text_left(true, true, false), 24.0 + TAB_ICON_W);
        // The Task View glyph takes the slot after the folder glyph's.
        assert_eq!(rail_text_left(false, true, true), 10.0 + 2.0 * TAB_ICON_W);
        assert_eq!(rail_text_left(true, false, true), 24.0 + TAB_ICON_W);
        let chrome = FenceChrome::new().unwrap();
        assert_eq!(
            chrome.rail_title_room(160.0, true, (false, false), None, false)
                - chrome.rail_title_room(160.0, true, (true, false), None, false),
            TAB_ICON_W
        );
    }

    #[test]
    fn chevron_turns_half_a_circle_with_the_roll() {
        assert_eq!(chevron_angle(0.0), 0.0);
        assert_eq!(chevron_angle(0.5), 90.0);
        assert_eq!(chevron_angle(1.0), 180.0);
        // Overshooting curves stay inside the half turn.
        assert_eq!(chevron_angle(1.2), 180.0);
        assert_eq!(chevron_angle(-0.1), 0.0);
        // Open by a hover expansion: the glyph of a rolled fence; kept open by a click: it turns.
        assert_eq!(chevron_angle(chevron_turn(0.0, 1.0)), 180.0);
        assert_eq!(chevron_angle(chevron_turn(0.0, 0.5)), 90.0);
        assert_eq!(chevron_angle(chevron_turn(0.0, 0.0)), 0.0);
        assert_eq!(chevron_angle(chevron_turn(1.0, 0.0)), 180.0);
    }

    /// The column's chevron is centred in the room under the tabs; while the window is shorter
    /// than that (mid collapse or expand) it stays under the last tab, hidden by the bottom edge.
    #[test]
    fn rail_chevron_stays_under_the_last_tab() {
        let r = TitleDeco::rail_chevron_box(100.0, 200.0, 76.0, None);
        assert_eq!((r.left, r.top, r.width()), (34.0, 162.0, 32.0));
        assert_eq!(
            TitleDeco::rail_chevron_box(100.0, 84.0, 76.0, None).top,
            82.0
        );
    }

    /// With its room above the tabs (GitHub #269) the chevron is centred there, and stays
    /// above the first tab while the window is shorter than that: the top edge hides it.
    #[test]
    fn rail_chevron_above_the_tabs_stays_above_the_first_tab() {
        let r = TitleDeco::rail_chevron_box(100.0, 200.0, 192.0, Some(124.0));
        assert_eq!((r.left, r.top, r.width()), (34.0, 6.0, 32.0));
        assert_eq!(
            TitleDeco::rail_chevron_box(100.0, 84.0, 76.0, Some(8.0)).top,
            -30.0
        );
    }

    /// Collapsed to its column, a fence marks no tab as the shown one; a dragged tab keeps its
    /// fill throughout.
    #[test]
    fn collapsed_column_shows_its_tabs_alike() {
        assert_eq!(rail_selected(true, false, 1.0), 1.0);
        assert_eq!(rail_selected(true, false, 0.25), 0.25);
        assert_eq!(rail_selected(true, false, 0.0), 0.0);
        assert_eq!(rail_selected(false, false, 1.0), 0.0);
        assert_eq!(rail_selected(false, true, 0.0), 1.0);
        assert_eq!(rail_selected(true, false, 1.3), 1.0);
    }

    /// A left tab column shows its chevron on hover while expanded and none once collapsed to
    /// the column; in between it fades with the roll, never popping at either end.
    #[test]
    fn rail_chevron_fades_with_the_collapse() {
        assert_eq!(rail_chevron_alpha(1.0, 0.0), 1.0);
        assert_eq!(rail_chevron_alpha(0.0, 0.0), 0.0);
        assert_eq!(rail_chevron_alpha(1.0, 1.0), 0.0);
        assert_eq!(rail_chevron_alpha(1.0, 0.25), 0.75);
        assert_eq!(rail_chevron_alpha(0.5, 0.5), 0.25);
        // Overshooting curves stay inside 0..=1.
        assert_eq!(rail_chevron_alpha(1.0, 1.2), 0.0);
        assert_eq!(rail_chevron_alpha(1.0, -0.1), 1.0);
    }

    /// The thumb keeps its centre while it widens, and that centre is the 12 DIP track's
    /// (6 DIP from the right edge, where the track fill and arrow buttons are centred too).
    #[test]
    fn scrollbar_thumb_widens_about_its_centre() {
        let w = 300.0;
        let rest = ScrollbarDraw::thumb_x(w, ScrollbarDraw::REST_WIDTH);
        let wide = ScrollbarDraw::thumb_x(w, ScrollbarDraw::EXPANDED_WIDTH);
        assert_eq!(rest, w - 7.0);
        assert_eq!(wide, w - 9.0);
        assert_eq!(
            rest + ScrollbarDraw::REST_WIDTH / 2.0,
            w - ScrollbarDraw::BAR_W / 2.0
        );
        let centre = |x: f32, width: f32| x + width / 2.0;
        assert_eq!(
            centre(rest, ScrollbarDraw::REST_WIDTH),
            centre(wide, ScrollbarDraw::EXPANDED_WIDTH)
        );
        // Intermediate widths stay between the two end positions.
        let mid = ScrollbarDraw::thumb_x(w, 4.0);
        assert!(mid < rest && mid > wide);
    }

    /// The wider box holds six 12 px CJK glyphs and stays inside the plate; in a fence that
    /// scrolls, names and plates end at the strip the resting thumb sits in.
    #[test]
    fn the_wider_name_box_and_the_scrollbar_strip() {
        // 48 px icons: an 80 DIP cell, 74 for a name that needs it, 76 for the plate.
        assert_eq!(80.0 - 2.0 * ICON_LABEL_SIDE_INSET_WIDE, 74.0);
        // The resting thumb sits inside the strip, 7 DIPs from the edge.
        let w = 240.0;
        let thumb = ScrollbarDraw::thumb_x(w, ScrollbarDraw::REST_WIDTH);
        assert_eq!(thumb, w - SCROLL_STRIP + 1.0);
        // The last column's cell ends at the fence's edge: its name, in the usual box, ends
        // where the strip starts.
        assert_eq!(w - ICON_LABEL_SIDE_INSET, w - SCROLL_STRIP);
        assert_eq!(NOTE_PAD_X, TEXT_LEFT);
    }

    /// A clock keeps the date form its width has room for at every height (a size is never
    /// rounded up past the width), and a time too wide for a narrow clock at the smallest
    /// size gives way to the one without seconds.
    #[test]
    fn a_clock_keeps_its_date_at_every_height_and_leaves_out_seconds_that_do_not_fit() {
        let chrome = FenceChrome::new().unwrap();
        let (time, long, short) = ("5:10", "2026年11月12日 星期四", "11月12日 周四");
        for h in 104..=520 {
            let got = chrome.clock_date(240.0, h as f32, time, long, short);
            assert_eq!(got, (long, "long"), "content height {h}");
        }
        assert_eq!(
            chrome.clock_time(86.0, 114.0, "5:09:59", &["5:09", "5:09"], long),
            ("5:09", "short")
        );
        assert_eq!(
            chrome.clock_time(240.0, 104.0, "5:09:59", &["5:09", "5:09"], long),
            ("5:09:59", "full")
        );
        // A 12 hour format: first the seconds go, then the marker.
        assert_eq!(
            chrome.clock_time(128.0, 114.0, "5:09:59 PM", &["5:09 PM", "5:09"], long),
            ("5:09 PM", "short")
        );
        assert_eq!(
            chrome.clock_time(86.0, 114.0, "5:09:59 PM", &["5:09 PM", "5:09"], long),
            ("5:09", "short")
        );
        // Nothing shorter to show: the time stays.
        assert_eq!(
            chrome.clock_time(86.0, 114.0, "5:09", &["", "5:09"], long),
            ("5:09", "full")
        );
    }

    /// A note's text measured for scrolling and for its editor: every line on screen has a
    /// top, a place and the point of its caret name each other, and Up and Down go one line
    /// on screen at a time.
    #[test]
    fn note_text_places_and_lines() {
        let chrome = FenceChrome::new().unwrap();
        let long = "给客户回邮件：确认报价单和交付日期，附上合同扫描件，然后把结果写进周报";
        let lines = [
            NoteLineDraw {
                text: "周会准备",
                todo: None,
            },
            NoteLineDraw {
                text: long,
                todo: Some(false),
            },
            NoteLineDraw {
                text: "",
                todo: None,
            },
            NoteLineDraw {
                text: "备注：周五前完成",
                todo: None,
            },
        ];
        let w = 260.0;
        let extent = chrome.note_extent(w, 1, &lines).unwrap();
        // The long to-do wraps: more tops than lines, rising from 0, inside the height.
        assert!(extent.tops.len() > lines.len(), "{:?}", extent.tops);
        assert_eq!(extent.tops[0], 0.0);
        assert!(
            extent.tops.windows(2).all(|p| p[1] > p[0]),
            "{:?}",
            extent.tops
        );
        assert!(extent.height > *extent.tops.last().unwrap());
        assert!(extent.line_step > 0.0);
        // An empty note takes nothing.
        let empty = [NoteLineDraw {
            text: " ",
            todo: None,
        }];
        assert_eq!(
            chrome.note_extent(w, 1, &empty).unwrap(),
            ToolTextExtent::default()
        );
        // The caret of a place, hit again, is that place: line starts, middles, ends.
        let len = |i: usize| lines[i].text.encode_utf16().count();
        for (line, at) in [
            (0, 0),
            (0, 2),
            (0, 4),
            (1, 0),
            (1, 5),
            (1, len(1)),
            (2, 0),
            (3, 3),
            (3, len(3)),
        ] {
            let (x, top, h) = chrome.note_caret(w, 1, &lines, line, at).unwrap();
            assert!(h > 10.0);
            assert_eq!(
                chrome.note_hit(w, 1, &lines, x, top + h / 2.0).unwrap(),
                (line, at),
                "caret of ({line}, {at}) at {x}, {top}"
            );
        }
        // A to-do's text starts right of its check box; a plain line at the text edge.
        assert_eq!(chrome.note_caret(w, 1, &lines, 0, 0).unwrap().0, NOTE_PAD_X);
        assert!(chrome.note_caret(w, 1, &lines, 1, 0).unwrap().0 > NOTE_PAD_X + NOTE_BOX);
        // Down from the first line goes into the to-do's first line on screen, down again
        // into its second (a later place of the same line), and Up comes back.
        let first = chrome.note_vertical(w, 1, &lines, 0, 0, 1).unwrap();
        assert_eq!(first.0, 1);
        let second = chrome
            .note_vertical(w, 1, &lines, first.0, first.1, 1)
            .unwrap();
        assert_eq!(second.0, 1);
        assert!(second.1 > first.1, "{first:?} then {second:?}");
        let back = chrome
            .note_vertical(w, 1, &lines, second.0, second.1, -1)
            .unwrap();
        assert_eq!(back, first);
        // Up on the first line and Down on the last stay.
        assert_eq!(
            chrome.note_vertical(w, 1, &lines, 0, 2, -1).unwrap(),
            (0, 2)
        );
        assert_eq!(chrome.note_vertical(w, 1, &lines, 3, 3, 1).unwrap(), (3, 3));
        // A point below all the text takes the last line, one above it the first.
        assert_eq!(
            chrome.note_hit(w, 1, &lines, 500.0, 900.0).unwrap(),
            (3, len(3))
        );
        assert_eq!(chrome.note_hit(w, 1, &lines, 0.0, -50.0).unwrap(), (0, 0));
        // A selection over the wrapped to-do has a box for each of its lines on screen.
        let laid = chrome.note_rows(w, 1, &lines).unwrap();
        let rows = &laid.0;
        let boxes = layout_selection(&rows[1].layout, 0, len(1), len(1));
        assert_eq!(
            boxes.len(),
            layout_line_tops(&rows[1].layout, rows[1].h).len()
        );
        assert!(boxes.len() >= 2);
        assert!(boxes.iter().all(|r| r.right > r.left && r.bottom > r.top));
    }

    #[test]
    fn hairlines_are_whole_device_pixels_at_every_dpi() {
        for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0, 2.5] {
            let px = Px::new(scale);
            let hair_px = px.hair() * scale;
            assert!(
                (hair_px - hair_px.round()).abs() < 1e-4,
                "{scale}: {hair_px}"
            );
            assert!(hair_px >= 1.0);
            // A snapped coordinate lands on a pixel boundary.
            let v = px.snap(7.3) * scale;
            assert!((v - v.round()).abs() < 1e-4, "{scale}");
            // The stroke rect is centred on whole pixels: edge ± hair/2 is on the grid.
            let r = px.stroke_rect(Rect::from_xywh(0.0, 0.0, 100.0, 50.0));
            let edge = (r.left - px.hair() / 2.0) * scale;
            assert!((edge - edge.round()).abs() < 1e-4, "{scale}");
            let w = (r.right - r.left + px.hair()) * scale;
            assert!((w - w.round()).abs() < 1e-3, "{scale}: {w}");
        }
        // 100 %: identity, the classic 0.5 centring.
        let px = Px::new(1.0);
        assert_eq!(px.hair(), 1.0);
        let r = px.stroke_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0));
        assert_eq!((r.left, r.top, r.right, r.bottom), (0.5, 0.5, 9.5, 9.5));
        assert_eq!(Px::new(0.0).hair(), 1.0);
        assert_eq!(Px::new(f32::NAN).scale, 1.0);
    }

    #[test]
    fn a_typed_text_starts_on_a_whole_pixel_at_every_scale() {
        // A box's text stands 27 DIPs in: 40.5 px at 150 %, where it starts at 41.
        for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
            let at = typed_origin(Px::new(scale), 27.0, 35.6875);
            for (v, from) in [(at.x, 27.0), (at.y, 35.6875)] {
                let px = v * scale;
                assert!((px - px.round()).abs() < 1e-3, "{scale}: {px}");
                assert!((v - from).abs() <= 0.5 / scale + 1e-4, "{scale}: {v}");
            }
        }
        assert_eq!(typed_origin(Px::new(1.5), 27.0, 0.0).x * 1.5, 41.0);
    }

    #[test]
    fn chevron_and_up_boxes() {
        let c = TitleDeco::chevron_box(300.0, 36.0);
        assert_eq!(
            (c.left, c.top, c.right, c.bottom),
            (264.0, 2.0, 296.0, 34.0)
        );
        let u = TitleDeco::up_box(36.0);
        assert_eq!((u.left, u.top, u.right, u.bottom), (6.0, 4.0, 34.0, 32.0));
    }

    #[test]
    fn empty_text_sits_in_the_upper_part_or_centres_when_short() {
        assert_eq!(empty_text_top(200.0), 48.0);
        assert_eq!(empty_text_top(60.0), 20.0);
        assert_eq!(empty_text_top(10.0), 0.0);
    }

    #[test]
    fn icon_dest_snaps_to_whole_pixels_and_detects_exact_copies() {
        // 364 px fence with 4 columns of 80 DIP cells puts the first 48 px icon at x = 21.5.
        let (r, exact) = icon_dest_px(48, 48, 21.5, 16.0, 48.0, 1.0);
        assert!(exact);
        assert_eq!((r.left, r.top, r.right, r.bottom), (22.0, 16.0, 70.0, 64.0));

        // Fractional DPI (125 %, 150 %, 175 %): exact pixel match stays snapped and 1:1.
        for (scale, px_size) in [(1.25f32, 60u32), (1.5, 72), (1.75, 84)] {
            let (r, exact) = icon_dest_px(px_size, px_size, 21.5, 16.3, 48.0, scale);
            assert!(exact, "scale {scale}");
            assert_eq!(r.left, r.left.round());
            assert_eq!(r.top, r.top.round());
            assert_eq!(r.right - r.left, px_size as f32);
            assert_eq!(r.bottom - r.top, px_size as f32);
        }

        // Non-square thumbnail keeps its aspect ratio and snaps to whole pixels.
        let (r, exact) = icon_dest_px(48, 36, 21.5, 16.0, 48.0, 1.0);
        assert!(exact);
        assert_eq!((r.left, r.top, r.right, r.bottom), (22.0, 22.0, 70.0, 58.0));

        // Zoomed / resized icon is not marked exact, but still snaps its destination box.
        let (r, exact) = icon_dest_px(48, 48, 10.25, 8.75, 64.0, 1.0);
        assert!(!exact);
        assert_eq!((r.left, r.top, r.right, r.bottom), (10.0, 9.0, 74.0, 73.0));
    }
}
