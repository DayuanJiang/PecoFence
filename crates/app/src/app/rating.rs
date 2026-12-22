//! Asking for a Microsoft Store rating, in the Store edition only: from a week after the first
//! start, a notice in the corner (`crate::notice`, 30 s) offers it right after the user opened
//! an item from a fence, a moment they look at the desktop. Its button opens the Store's own
//! rating dialog; the button or × ends the asking. A card that left by itself comes again
//! three days later at the earliest, three cards in all; so does a card that a full-screen
//! program or a presentation took away (`watch_rating_card`). Windows keeps a window that a
//! background app opens behind the active one, so the dialog only ever follows a click (the
//! notice, or the row 「给 PecoFence 评分」 on the 「关于」 page, which the Store edition
//! always has).

use super::*;
use pecofence_platform::store::{self, RatingOutcome};

/// `notice` in the usage statistics: the card and how it ended (`update.action`).
fn record_notice(card: &str, event: crate::notice::NoticeEvent) {
    use crate::notice::NoticeEvent;
    let answer = match event {
        NoticeEvent::Action => "action",
        NoticeEvent::Dismissed => "dismissed",
        NoticeEvent::Declined => "declined",
    };
    pecofence_core::usage::event_named("notice", &format!("{card}.{answer}"));
}

/// How long PecoFence is in use before it asks.
const ASK_AFTER: u64 = 7 * 24 * 60 * 60;
/// A card that left by itself is followed by the next one this much later at the earliest.
const ASK_AGAIN_AFTER: u64 = 3 * 24 * 60 * 60;
/// How many cards come in all when each one is left alone.
const MAX_CARDS: u32 = 3;
/// While the rating card shows: a look once a second at whether Windows still accepts
/// notifications (`App::watch_rating_card`).
pub(super) const TIMER_RATING_WATCH: usize = 136;
/// Kept beside config.json, so each test instance has its own.
const FILE: &str = "rating.json";

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    /// Unix seconds of the first start that knew about rating.
    first_seen: u64,
    /// A card came up. Versions up to 0.5.1 know only this and ask once.
    asked: bool,
    /// How many cards came up (a file of 0.5.1 or older has none: its `asked` is one card),
    /// and when the last one did (unix seconds).
    shown: u32,
    last_shown: u64,
    /// The card's button or × was pressed, or the row on the 「关于」 page: no more cards.
    answered: bool,
}

impl Saved {
    fn cards(&self) -> u32 {
        self.shown.max(u32::from(self.asked))
    }
}

pub(super) struct RatingPrompt {
    path: PathBuf,
    saved: Saved,
    /// The rating notice while it is on screen.
    notice: Option<crate::notice::Notice>,
    /// Showing the notice failed this run; do not retry at every open.
    failed: bool,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Whether the record lets a card come now (the edition, the user's notification state and
/// the moment are the caller's): nobody answered one, fewer than [`MAX_CARDS`] came, the first
/// start is a week ago and the last card three days.
fn due(now: u64, saved: &Saved) -> bool {
    !saved.answered
        && saved.cards() < MAX_CARDS
        && now.saturating_sub(saved.first_seen) >= ASK_AFTER
        && now.saturating_sub(saved.last_shown) >= ASK_AGAIN_AFTER
}

/// The Store edition, where a rating can be asked for. `PECOFENCE_RATING_PROMPT=now` makes
/// any edition count as it (tests; without a package the Store's page opens instead of its
/// rating dialog).
pub(super) fn store_edition() -> bool {
    pecofence_platform::process::is_packaged()
        || pecofence_core::brand::var("PECOFENCE_RATING_PROMPT").is_ok_and(|v| v == "now")
}

impl RatingPrompt {
    /// `persist`: record the first start on disk (the Store edition; other editions never ask
    /// and leave no file behind).
    pub(super) fn load(config_dir: &Path, persist: bool) -> Self {
        let path = config_dir.join(FILE);
        let saved = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
            .filter(|s| s.first_seen > 0);
        let mut prompt = Self {
            path,
            saved: saved.unwrap_or_default(),
            notice: None,
            failed: false,
        };
        if prompt.saved.first_seen == 0 {
            prompt.saved.first_seen = unix_now();
            if persist {
                prompt.save();
            }
        }
        prompt
    }

    /// The card's button or ×, or the row on the 「关于」 page: no card comes again. `asked`
    /// goes with it: the row can be used before any card came, and a 0.5.1 that the user goes
    /// back to reads only `asked` (it would ask, and write the record back without `answered`).
    fn answered(&mut self) {
        if !self.saved.answered || !self.saved.asked {
            self.saved.answered = true;
            self.saved.asked = true;
            self.save();
        }
    }

    fn save(&self) {
        // The first start records itself before the first configuration save made the folder.
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec_pretty(&self.saved)
            && let Err(error) = std::fs::write(&self.path, json)
        {
            tracing::warn!(%error, "rating state not saved");
        }
    }
}

impl App {
    /// An item of a fence has just opened: the user is at the desktop, so the rating is offered
    /// now when it is due (`due`), Windows would show a notification and no other card is up.
    pub(super) fn offer_rating_after_open(&mut self) {
        let now = unix_now();
        if !store_edition() || !due(now, &self.rating.saved) {
            return;
        }
        let accepts = store::user_accepts_notifications();
        let other_card = self.notice_showing();
        let failed = self.rating.failed;
        tracing::info!(
            cards = self.rating.saved.cards(),
            accepts,
            other_card,
            failed,
            "rating card is due after an item was opened"
        );
        if !accepts || other_card || failed {
            return;
        }
        match crate::notice::Notice::show(
            &self.ctx,
            pecofence_core::i18n::text("喜欢 PecoFence 吗？"),
            pecofence_core::i18n::text("在 Microsoft Store 给它打个分，几秒钟就好。"),
            pecofence_core::i18n::text("去评分"),
            crate::notice::locale(),
            &self.notice_avoid_rects(),
        ) {
            Ok(notice) => {
                self.rating.notice = Some(notice);
                window::set_timer(self.control.hwnd(), TIMER_RATING_WATCH, 1000);
                let saved = &mut self.rating.saved;
                saved.shown = saved.cards() + 1;
                saved.last_shown = now;
                saved.asked = true;
                self.rating.save();
                tracing::info!(
                    card = self.rating.saved.shown,
                    of = MAX_CARDS,
                    "offered a Store rating"
                );
            }
            Err(error) => {
                self.rating.failed = true;
                tracing::warn!(%error, "rating notice not shown");
            }
        }
    }

    /// `TIMER_RATING_WATCH`, once a second while the rating card shows: when Windows does not
    /// accept notifications any more (a game opened from the fence fills the screen, a
    /// presentation began), the card goes at once. It counts as left alone: it comes again
    /// later (`due`). The card about the Windows icons (`offer_icons_twice`) goes the same
    /// way; that one was shown and does not come again.
    pub(super) fn watch_rating_card(&mut self) {
        let icons_twice = matches!(self.welcome, Some((_, welcome::Welcome::IconsTwice)));
        if self.rating.notice.is_none() && !icons_twice {
            return;
        }
        if store::user_accepts_notifications() {
            window::set_timer(self.control.hwnd(), TIMER_RATING_WATCH, 1000);
            return;
        }
        // Dropped, not faded out: nothing of it stays over the full-screen program.
        if icons_twice {
            self.welcome = None;
            tracing::info!(
                "icons twice card taken away: a full-screen program or a presentation came up"
            );
        }
        if self.rating.notice.take().is_some() {
            pecofence_core::usage::event_named("notice", "rating.timeout");
            tracing::info!(
                cards = self.rating.saved.cards(),
                "rating card taken away: a full-screen program or a presentation came up"
            );
        }
    }

    /// A notice was clicked or went away. The welcome and the rating offer never show at
    /// the same time.
    pub(super) fn on_notice(&mut self, card: isize, event: crate::notice::NoticeEvent) {
        // Two cards can be up (an undo card above a tip): the event names its card.
        let is = |n: &crate::notice::Notice| n.hwnd().0 as isize == card;
        if let Some(notice) = self.light.notice.take_if(|n| is(n)) {
            return notice.leave();
        }
        if let Some((notice, fence)) = self.undo_notice.take_if(|(n, _)| is(n)) {
            record_notice("undo", event);
            notice.leave();
            self.on_undo_notice(fence, event);
            return;
        }
        if let Some((notice, which)) = self.welcome.take_if(|(n, _)| is(n)) {
            record_notice(which.usage_name(), event);
            // 「下一条」: the card stays and shows the next tip.
            if let Some(next) = self.next_tip(&which, event) {
                self.show_next_tip(notice, next);
                return;
            }
            // A card that the answer brings up (「已添加整理规则」 after 「添加规则」) takes this
            // card's place where it stands; else this one fades out.
            if event == crate::notice::NoticeEvent::Action {
                notice.hold();
                self.answered_card = Some(notice);
            } else {
                notice.leave();
            }
            self.on_welcome_notice(which, event);
            if let Some(notice) = self.answered_card.take() {
                notice.leave();
            }
            self.resume_displaced_tip();
            return;
        }
        if self.update_notice().is_some_and(is) {
            // The card after a ZIP update that failed counts apart from the update card.
            let card = if self.update_failure_card() {
                "update_failed"
            } else {
                "update"
            };
            record_notice(card, event);
            self.on_update_notice(event);
            return;
        }
        let Some(notice) = self.rating.notice.take_if(|n| is(n)) else {
            tracing::debug!(?event, "notice event from a card that is gone");
            return;
        };
        // Left alone until its time ran out: it comes again (`due`).
        let untouched = event == crate::notice::NoticeEvent::Dismissed && notice.timed_out();
        if untouched {
            pecofence_core::usage::event_named("notice", "rating.timeout");
        } else {
            record_notice("rating", event);
            self.rating.answered();
        }
        tracing::info!(
            ?event,
            untouched,
            cards = self.rating.saved.cards(),
            "rating card ended"
        );
        notice.leave();
        if event == crate::notice::NoticeEvent::Action {
            self.open_store_rating();
        }
    }

    /// `Command::CardKeys`: F6 in fence window `from`, or in the Peek (null). The card on
    /// screen (the undo card first, then a tip or an offer) takes the keyboard; the fence's
    /// focus mark goes, as when the keyboard leaves it for another fence.
    pub(super) fn card_takes_keys(&mut self, from: HWND) {
        let front = desktop::foreground_window();
        let took = self
            .undo_notice
            .iter()
            .map(|(n, _)| n)
            .chain(self.notices())
            .next()
            .is_some_and(|card| card.take_keyboard());
        tracing::info!(
            took,
            in_fence = !from.0.is_null(),
            "F6: card asked to take the keyboard"
        );
        if !took {
            return;
        }
        if let Some(w) = self.fences.values().find(|w| w.hwnd() == from) {
            w.keyboard_left();
        }
        self.card_keys_back = Some((front, from));
    }

    /// `Command::CardKeysBack`: the keyboard goes back to the window that had it before F6,
    /// and the fence it was in shows its focus mark again. Nothing when the user has gone on
    /// to another window meanwhile.
    pub(super) fn card_gives_keys_back(&mut self) {
        let Some((front, from)) = self.card_keys_back.take() else {
            return;
        };
        let on_card = desktop::class_name(desktop::foreground_window()) == "PecoFence.Notice";
        tracing::info!(on_card, "the keyboard goes back from the card");
        if !on_card {
            return;
        }
        window::bring_to_front(front);
        if let Some(w) = self.fences.values().find(|w| w.hwnd() == from) {
            w.focus_by_keyboard();
        }
    }

    /// After a card event: the card that had the keyboard was answered and is leaving (no
    /// card on screen has it now): the keyboard goes back where it came from.
    pub(super) fn card_keys_settle(&mut self) {
        if self.card_keys_back.is_some() && !self.notices().any(|n| n.has_keyboard()) {
            self.card_gives_keys_back();
        }
    }

    /// Where the cards on screen stand (screen px): another card keeps clear of them.
    pub(super) fn notice_rects(&self) -> Vec<RECT> {
        self.notices()
            .map(|n| window::window_rect(n.hwnd()))
            .collect()
    }

    /// A welcome, what's-new, 对话框跳转 or rating notice is on screen.
    pub(super) fn notice_showing(&self) -> bool {
        self.welcome.is_some()
            || self.rating.notice.is_some()
            || self.undo_notice.is_some()
            || self.update_notice_open()
    }

    /// The notices on screen: a tip, the rating offer, an undo, the update card.
    pub(super) fn notices(&self) -> impl Iterator<Item = &crate::notice::Notice> {
        self.welcome
            .iter()
            .map(|(n, _)| n)
            .chain(&self.rating.notice)
            .chain(self.undo_notice.iter().map(|(n, _)| n))
            .chain(self.update_notice())
            .chain(&self.light.notice)
    }

    /// After a render stack rebuild: the notice on screen draws on the new device.
    pub(super) fn redraw_notices(&self) {
        for notice in self.notices() {
            notice.redraw();
        }
    }

    /// The front window changed (`foreground`): a card under another program's topmost
    /// window, such as the taskbar's hidden icons, goes below it.
    pub(super) fn notices_below(&self, foreground: HWND) {
        for notice in self.notices() {
            notice.go_below(foreground);
        }
    }

    /// The Store's rating dialog, centred on the settings window when it is open, otherwise
    /// on the screen with the pointer. Falls back to the product's review page in the Store.
    /// Whoever comes here (the card's button, the row on the 「关于」 page) is not asked again.
    pub(super) fn open_store_rating(&mut self) {
        self.rating.answered();
        // The test switch in another edition goes straight to the Store's page. (On a Windows
        // without the Microsoft Store, such as the Server 2025 test boxes, the Store's own
        // code faults when asked for the dialog: a read of address 0 in
        // Windows.ApplicationModel.Store.dll, with a package and without, in 0.5.1 too.)
        if !pecofence_platform::process::is_packaged() {
            tracing::info!(
                "store rating dialog unavailable without a package; opening the Store page"
            );
            return open_store_page();
        }
        let owner = match &self.settings {
            Some(host) => host.hwnd(),
            None => {
                // The control window is a hidden 0×0 popup; the dialog centres on it.
                let cursor = window::cursor_pos();
                if let Some(info) =
                    monitors::query(monitors::monitor_from_point(cursor.x, cursor.y))
                {
                    let work = info.work_area;
                    let _ = self.control.set_bounds(
                        (work.left + work.right) / 2,
                        (work.top + work.bottom) / 2,
                        0,
                        0,
                    );
                }
                self.control.hwnd()
            }
        };
        let request = store::request_rating(owner, |outcome| {
            let (what, code) = match outcome {
                RatingOutcome::Rated { updated: false } => ("rated", 0),
                RatingOutcome::Rated { updated: true } => ("updated", 0),
                RatingOutcome::Cancelled => ("cancelled", 0),
                RatingOutcome::NetworkError => ("network error", 0),
                RatingOutcome::Failed(hr) => ("failed", hr.0),
            };
            tracing::info!(what, code, "store rating dialog closed");
        });
        if let Err(error) = request {
            tracing::warn!(%error, "store rating dialog unavailable; opening the Store page");
            open_store_page();
        }
    }
}

/// The product's review page in the Store.
fn open_store_page() {
    let page = format!(
        "ms-windows-store://review/?ProductId={}",
        pecofence_core::brand::STORE_PRODUCT_ID
    );
    super::items::open_detached(page, None, "Store page", |_| ());
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 60 * 60;

    /// `first_seen` 0; `cards` came, the last at `last_shown`.
    fn saved(cards: u32, last_shown: u64, answered: bool) -> Saved {
        Saved {
            first_seen: 0,
            asked: cards > 0,
            shown: cards,
            last_shown,
            answered,
        }
    }

    #[test]
    fn a_card_left_alone_comes_again_three_days_later_three_times_in_all() {
        // (now in days, cards so far, the last card's day, answered) -> a card may come
        let table = [
            // The first card: a week after the first start.
            (6, 0, 0, false, false),
            (7, 0, 0, false, true),
            // Left alone: again three days after it, and once more three days after that.
            (9, 1, 7, false, false),
            (10, 1, 7, false, true),
            (12, 2, 10, false, false),
            (13, 2, 10, false, true),
            // Three cards came: no fourth.
            (100, 3, 13, false, false),
            // The button or × was pressed, on whichever card.
            (100, 1, 7, true, false),
            (100, 2, 10, true, false),
        ];
        for (day, cards, last, answered, expected) in table {
            assert_eq!(
                due(day * DAY, &saved(cards, last * DAY, answered)),
                expected,
                "day {day}, {cards} cards, the last on day {last}, answered {answered}"
            );
        }
        // A clock set back does not underflow.
        assert!(!due(
            0,
            &Saved {
                first_seen: 7 * DAY,
                ..Saved::default()
            }
        ));
        assert!(!due(8 * DAY, &saved(1, 9 * DAY, false)));
    }

    /// 0.5.1 and older wrote `asked` when their one card showed, clicked or not, and nothing
    /// else: that card counts as the first of the three.
    #[test]
    fn a_record_of_an_older_version_counts_as_one_card() {
        let old: Saved = serde_json::from_str(r#"{ "firstSeen": 1, "asked": true }"#).unwrap();
        assert_eq!((old.cards(), old.answered), (1, false));
        assert!(due(30 * DAY, &old));
        // And an older version reads this one's record: a card that came is `asked`.
        let json = serde_json::to_string(&saved(2, 10 * DAY, false)).unwrap();
        assert!(
            json.contains(r#""asked":true"#) && json.contains(r#""firstSeen":0"#),
            "{json}"
        );
    }

    #[test]
    fn the_state_file_survives_and_a_missing_one_starts_the_week() {
        let dir = std::env::temp_dir().join(format!("pecofence-rating-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        RatingPrompt::load(&dir, false);
        assert!(!dir.join(FILE).exists());
        let first = RatingPrompt::load(&dir, true);
        assert!(first.saved.first_seen > 0 && !first.saved.asked);
        let mut again = RatingPrompt::load(&dir, true);
        assert_eq!(again.saved.first_seen, first.saved.first_seen);
        again.saved.answered = true;
        again.save();
        assert!(RatingPrompt::load(&dir, true).saved.answered);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The row on the 「关于」 page can be used before any card came. A 0.5.1 that the user goes
    /// back to reads only `firstSeen` and `asked`: without `asked` it would ask, and write the
    /// record back without `answered`.
    #[test]
    fn an_answer_before_any_card_reads_as_asked_in_0_5_1() {
        #[derive(Default, serde::Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        struct Record051 {
            first_seen: u64,
            asked: bool,
        }
        let dir = std::env::temp_dir().join(format!("pecofence-answered-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut prompt = RatingPrompt::load(&dir, true);
        prompt.answered();
        let old: Record051 =
            serde_json::from_slice(&std::fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert!(old.asked && old.first_seen > 0);
        let again = RatingPrompt::load(&dir, true);
        assert!(again.saved.answered && !due(u64::MAX, &again.saved));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
