//! Timer ids, delays, geometry and motion constants shared by the fence window modules.

use super::*;

pub(super) const RESIZE_BORDER_DIP: f32 = 6.0;
/// What a fence answers to `WM_APP_TAB_RAIL` when its title row is along its bottom edge
/// (`title_below`); -1 is a fence that takes no merge, 0 a row at the top, more the width of
/// a left tab column.
pub(super) const TAB_RAIL_ROW_BELOW: i32 = -2;
/// On a PC that draws without a graphics card: the most icons that glide or fade at once in
/// a fence's view (`prune_content_motion`); more take their places without the motion. A
/// screen of 1920 x 1080 shows about 250 cells, so this is most of a screenful there.
pub(super) const MOTION_MAX_ICONS: usize = 200;
/// How far 「桌面」's "+N" mark stands from the right and bottom edges of the work area (DIPs).
pub(super) const SPILL_MARK_INSET: f32 = 8.0;
/// How far along an edge its corner reaches (the diagonal resize): a normal window's corner
/// answers for about this much of each edge.
pub(super) const RESIZE_CORNER_DIP: f32 = 16.0;
/// Opacity of the items a Peek search does not match.
pub(super) const SEARCH_DIM_ALPHA: f32 = 0.15;
/// Selection-fill strength of the Peek search matches other than the current one (which is
/// fully selected).
pub(super) const SEARCH_MATCH_SELECTION: f32 = 0.5;
/// Opacity of the tab pills a Peek search finds nothing in.
pub(super) const SEARCH_TAB_DIM_ALPHA: f32 = 0.4;
/// Esc registered as a hotkey on the fence for the length of a title drag in the system move
/// loop (`on_entersizemove`): the loop hears the keyboard only while the fence has the focus.
pub(super) const HOTKEY_MOVE_ESC: i32 = 1;
pub(super) const TIMER_PEEK_OPEN: usize = 31;
pub(super) const TIMER_PEEK_CLOSE: usize = 32;
pub(super) const TIMER_SHADOW: usize = 33;
/// Fades an "inactive" scrollbar out 2 s after the last scroll / pointer activity (WinUI
/// ScrollView no-indicator countdown).
pub(super) const TIMER_SCROLLBAR: usize = 34;
/// Explorer's "slow double-click" rename: a second click on the label of the already-selected
/// item enters rename once the double-click interval has passed without a double-click.
pub(super) const TIMER_RENAME: usize = 35;
/// Infotip delay (SPI_GETMOUSEHOVERTIME) after the pointer settles on an item / tab / button.
pub(super) const TIMER_TIP: usize = 36;
/// How soon a tip that waits for Windows' first-text preparation is tried again
/// (`pecofence_platform::tooltip::text_ready`).
pub(super) const TIP_RETRY_MS: u32 = 100;
/// Infotip auto-pop (SPI_GETMESSAGEDURATION, default 5 s), comctl32's TTDT_AUTOPOP equivalent;
/// TTF_TRACK tips do not pop on their own.
pub(super) const TIMER_TIP_HIDE: usize = 38;
/// While a row of a plugin's view is dragged among its siblings: Esc is looked for (the fence
/// need not have the keyboard) and the rows scroll while the pointer rests near an edge.
pub(super) const TIMER_REORDER: usize = 65;
/// Overlay scrollbar expand / contract begin delays (WinUI ScrollBarExpandBeginTime 0.4 s and
/// ScrollBarContractBeginTime 0.5 s): the thumb widens only after the pointer has rested on
/// it and stays wide for a moment after it leaves.
pub(super) const TIMER_SCROLLBAR_EXPAND: usize = 39;
pub(super) const TIMER_SCROLLBAR_CONTRACT: usize = 40;
/// Track-click paging auto-repeat while the button is held.
pub(super) const TIMER_SCROLL_REPEAT: usize = 41;
/// A drag resting on a rolled fence's title unrolls it after the hover delay (Explorer's
/// navigation pane spring-loads a collapsed folder under a drag the same way).
pub(super) const TIMER_DRAG_PEEK: usize = 42;
/// A drag rests on the pill of a tab that is not shown: that tab shows after the hover delay.
pub(super) const TIMER_DRAG_TAB: usize = 64;
/// A dragged icon rested on a place between the icons, which make room (`DropGap`).
pub(super) const TIMER_DROP_ROOM: usize = 63;
/// How long the pointer rests on a place before the icons make room there.
pub(super) const DROP_ROOM_DWELL_MS: u32 = 120;
/// How far the pointer may drift meanwhile and still count as resting.
pub(super) const DROP_ROOM_REST_DIP: f32 = 6.0;
pub(super) const TIMER_VISIBILITY_FINISH: usize = 43;
pub(super) const TIMER_CONTENT_FINISH: usize = 44;
/// The pointer rests on another tab with `rollUp.switchTabOnHover` on: switch to it after the
/// hover delay.
pub(super) const TIMER_TAB_HOVER: usize = 45;
/// Once a hover has switched a tab, the next tab the pointer comes to in the same strip is
/// switched to after this wait instead of the hover delay (Windows shows the next tooltip after
/// a fifth of the hover time and a menu bar opens the next menu at once). Long enough that a
/// pointer sweeping to a far tab does not show every tab on its way.
pub(super) const TAB_HOVER_NEXT_MS: u32 = 50;
/// The short wait ends when the pointer has been off the tabs this long, or a button is pressed.
pub(super) const TAB_HOVER_NEXT_KEEP: Duration = Duration::from_secs(1);
/// Polls the right button during a title drag in the system move loop: the loop sends
/// WM_MOVING only while the pointer moves, so a right click on a resting pointer went unseen.
pub(super) const TIMER_MOVE_RBUTTON: usize = 46;
/// Explorer's single-click open: the pointer rests on an item for the hover time
/// (SPI_GETMOUSEHOVERTIME), which selects it, as on the desktop.
pub(super) const TIMER_HOVER_SELECT: usize = 47;
/// 时钟与日期: redraws a clock fence at the next minute (or second) boundary.
pub(super) const TIMER_CLOCK: usize = 48;
/// A fence just made has faded in (167 ms): its name box opens (`rename_after_fade_in`).
pub(super) const TIMER_NAME_BOX: usize = 49;
/// The activation went away while a file operation of PecoFence's own ran, and the selection
/// kept its colour (`on_activate`). This timer looks every `ACTIVE_SYNC_MS` whether the
/// operation is over; then `TIMER_ACTIVE_SYNC_END` fires once, after the shell has given the
/// activation back (about 0.2 s after the end), and the colour follows the real state again.
pub(super) const TIMER_ACTIVE_SYNC: usize = 60;
pub(super) const TIMER_ACTIVE_SYNC_END: usize = 61;
/// The names beyond the rows in view are fitted in pieces while the fence rests
/// (`fit_ahead_tick`). Armed by a content draw while names are missing; it ends by itself
/// when every item has its name, so a fence at rest has no timer.
pub(super) const TIMER_FIT_AHEAD: usize = 62;
/// How long nothing must be drawn and no key or mouse input arrive before a piece is fitted.
pub(super) const FIT_AHEAD_REST_MS: u32 = 300;
/// The pause between two pieces: input and painting come first.
pub(super) const FIT_AHEAD_PAUSE_MS: u32 = 10;
/// The work of one piece.
pub(super) const FIT_AHEAD_PIECE: Duration = Duration::from_micros(2500);
/// How often in a row the fitting may find the fence moving or the user busy before it gives
/// up until the next content draw (6 s): a fence that animates all the time (a script that
/// redraws, a held key) must not keep a timer of ours alive for good.
pub(super) const FIT_AHEAD_WAITS: u8 = 20;
pub(super) const ACTIVE_SYNC_MS: u32 = 500;
/// DWM can suspend completion callbacks for fully occluded windows. UI state must still
/// settle after the longest (250 ms) transition, independently of compositor visibility.
pub(super) const COMPOSITION_FINISH_MS: u32 = 400;
/// The selected (anchor) item's label unfolds to its full name like the desktop's focused
/// icon. Windows is uncapped; six lines keep a 255-character name from covering two rows in a
/// small fence.
pub(super) const MAX_UNFOLD_LINES: u32 = 6;
pub(super) const SCROLLBAR_EXPAND_BEGIN_MS: u32 = 400;
pub(super) const SCROLLBAR_CONTRACT_BEGIN_MS: u32 = 500;
/// Win32 scrollbar SCROLL_FIRST_DELAY / SCROLL_REPEAT_DELAY.
pub(super) const SCROLL_PAGE_FIRST_MS: u32 = 200;
pub(super) const SCROLL_PAGE_REPEAT_MS: u32 = 50;
/// Inactive-scrollbar linger after the last activity (WinUI ScrollView `s_noIndicatorCountdown`).
pub(super) const SCROLLBAR_LINGER_MS: u32 = 2000;
/// Marquee auto-scroll: a per-frame velocity proportional to how far the pointer is outside
/// the item area (DIP/s per DIP of overshoot, clamped), like Explorer's list view.
pub(super) const MARQUEE_SCROLL_GAIN: f32 = 12.0;
pub(super) const MARQUEE_SCROLL_MIN: f32 = 60.0;
pub(super) const MARQUEE_SCROLL_MAX: f32 = 1200.0;
/// OLE drag auto-scroll: a pointer inside the item area within this many DIPs of its top /
/// bottom edge scrolls, faster the closer it is to the edge (roughly one list row deep).
pub(super) const DRAG_SCROLL_ZONE_DIP: f32 = 20.0;
pub(super) const DRAG_SCROLL_MIN: f32 = 120.0;
pub(super) const DRAG_SCROLL_MAX: f32 = 720.0;
/// The drag must linger in the zone this long before the scroll starts (oleidl default).
pub(super) const DRAG_SCROLL_ARM: Duration = Duration::from_millis(50);
/// Explorer / ListView type-to-select: the typed prefix resets after this pause.
pub(super) const TYPE_AHEAD_TIMEOUT: Duration = Duration::from_millis(1000);
/// How long a fence waits for the icons of the user's own Delete to go (`UserDelete`): the shell
/// deletes within a second or two once Windows' question, if any, is answered.
pub(super) const USER_DELETE_WAIT: Duration = Duration::from_secs(10);
/// Pointer within this many DIPs of the right edge counts as "on the scrollbar".
pub(super) const SCROLLBAR_HOT_DIP: f32 = 12.0;
/// Right resize border left beside a shown scrollbar (the expanded thumb ends 3 DIP from the
/// edge; the rest of the 12 DIP strip belongs to the bar).
pub(super) const SCROLLBAR_RESIZE_BORDER_DIP: f32 = 3.0;
pub(super) const WM_NCLBUTTONUP: u32 = 0x00A2;
pub(super) const WM_NCRBUTTONDOWN: u32 = 0x00A4;
pub(super) const WM_NCRBUTTONDBLCLK: u32 = 0x00A6;
/// The second right press of a double-click (CS_DBLCLKS): a press like any other for the fence.
pub(super) const WM_RBUTTONDBLCLK: u32 = 0x0206;
/// `SC_MOVE | HTCAPTION`: starts the caption drag loop as if the title had just been pressed.
pub const SC_MOVE_CAPTION: usize = 0xF012;

/// Shadow bitmaps are re-uploaded (`UpdateLayeredWindow`, several ms for a large fence) at most
/// this often while the body is being resized *interactively*; a trailing update catches the
/// final geometry. Animated (frame-clock) resizes bypass the throttle so the shadow stays
/// attached to the plate like a DWM shadow.
pub(super) const SHADOW_MIN_INTERVAL_MS: u128 = 40;
/// The shortest interval between two of those uploads: one frame at 60 Hz, for a shadow that
/// is cheap to make (`shadow_interval_ms`).
pub(super) const SHADOW_FRAME_MS: u128 = 15;
/// Hover-peek closes this long after the pointer left (no Fluent reference value).
pub(super) const PEEK_CLOSE_MS: u32 = 400;
pub(super) const SNAP_DIST_DIP: i32 = 10;
/// Tab header geometry (DIPs).
pub(super) const TAB_MIN_W: f32 = 48.0;
pub(super) const TAB_MAX_W: f32 = 160.0;
pub(super) const TAB_GAP: f32 = 4.0;
pub(super) const TAB_LEFT: f32 = 8.0;
/// Right-hand title space reserved for the chevron / rolled item count.
pub(super) const TAB_RIGHT_RESERVE: f32 = 44.0;
/// The part of a title row filled by its tabs that stays free before the chevron's room (DIPs):
/// a handle to move the fence by, as the left tab column keeps one (feedback #286 point 7).
pub(super) const TAB_HANDLE_W: f32 = 24.0;
/// Room a scrolled tab strip keeps beside the active tab where more tabs lie behind the strip's
/// end: 16 DIP of the next tab, then the fade.
pub(super) const TAB_SCROLL_MARGIN: f32 = 16.0 + pecofence_render::fence_chrome::STRIP_FADE_W;
/// A tab dragged along a scrolled strip, or a fence dragged over it to merge, scrolls the strip
/// while the pointer is this close to an end (DIPs), at this speed (DIPs per second).
pub(super) const TAB_EDGE_ZONE: f32 = 32.0;
pub(super) const TAB_EDGE_SPEED: f32 = 360.0;
/// Left tab column width limits (DIPs) and what a row needs beside its caption: 10 before
/// it and 8 after, 14 more before it when a tab shows a colour dot.
pub(super) const TAB_RAIL_MIN_W: f32 = 96.0;
pub(super) const TAB_RAIL_MAX_W: f32 = 160.0;
pub(super) const TAB_RAIL_TEXT_ROOM: f32 = 18.0;
/// The least height of a row in the left tab column (DIPs): a caption with a little air. A
/// column too short for its rows at this height scrolls, as a title row too narrow does.
pub(super) const RAIL_ROW_MIN: f32 = 24.0;
pub(super) const TAB_RAIL_DOT_ROOM: f32 = 14.0;
/// Width of the insertion gap a tabbed strip opens for a fence dragged over it (WinUI TabView's
/// default tab width; the merged tab is laid out for real once it lands).
pub(super) const TAB_MERGE_GAP_W: f32 = 96.0;

/// In-place drag image limits (Explorer's DefView renders the selection in place only for a
/// small footprint; beyond it the shell's thumbnail stack + count badge is used): at most this
/// many items and this footprint in DIPs — a 2×2 block of 96 px icons or 3×2 of 48 px still
/// lifts off in place, any Rows-layout selection wider than that does not.
pub(super) const DRAG_IMAGE_MAX_ITEMS: usize = 4;
pub(super) const DRAG_IMAGE_MAX_DIP: f32 = 320.0;

/// Dragging a tab header this far (DIPs) out of the title row splits it into its own fence.
pub(super) const TAB_DETACH_DIP: f32 = 28.0;

/// WinUI ScrollBarVerticalThumbMinHeight.
pub(super) const SCROLLBAR_THUMB_MIN: f32 = 30.0;

/// The lock glyph's pulse when the lock refuses a drag: opacity 1 to `LOCK_PULSE_LOW` and back.
pub(super) const LOCK_PULSE: Duration = Duration::from_millis(250);
pub(super) const LOCK_PULSE_LOW: f32 = 0.4;

/// Scale of a fence at the start of its entrance / end of its exit (Fluent Direct Entrance).
pub(super) const ENTRANCE_SCALE: f32 = 0.97;
/// Distance (DIPs) the incoming tab content slides from the side of the new tab. Fluent
/// publishes no figure for page-refresh slides; fences are small, so this stays short.
pub(super) const TAB_SLIDE_DIP: f32 = 24.0;
