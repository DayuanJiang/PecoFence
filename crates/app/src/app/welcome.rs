//! Notices in the corner (`crate::notice`, 30 s each) that show what PecoFence can do:
//! - the first start shows a few tips one after another (making, hiding and peeking at fences,
//!   tabs); 「下一条」 shows the next, the last one's button opens the online manual (also on
//!   Settings › 「关于」), × or the timeout ends them;
//! - a start after an update to a release with a what's-new notice shows that once. The one of
//!   0.5.7 offers 菜单样式 Windows 11, and its button switches to it; it stays away where the
//!   menus have that look already or cannot have it (Windows 10, a high-contrast theme);
//! - while 对话框跳转 is off, the first file dialog that comes up while File Explorer shows
//!   another folder is offered a jump there (`dialog_jump::set_offering`), once; taking it jumps
//!   the dialog and switches the tool on;
//! - 功能提示 (Settings › 常规, `featureTips`): three cards, each once ever, when a feature
//!   would help right then: 收起 once the user's new fence makes four fences besides 「桌面」;
//!   在桌面显示此文件夹 when a folder in a fence is opened for the third time; a rule after
//!   three files of one extension were dragged into one fence in a run. A card that cannot show
//!   (another card is up) waits for the next such moment; the two offers take the place of a
//!   tip (a first-start tip, the 收起 card), which comes back afterwards, and the 收起 card
//!   waits until the name box of the fence just made has closed. A fourth card of the kind,
//!   once ever: the first time a double-click on the desktop hides the fences, it says how
//!   they come back, and it leaves when they do (`offer_hide_tip`, feedback #339).
//!
//! - Liquid Glass over a live wallpaper whose picture cannot be read (Wallpaper Engine's scene
//!   wallpapers): one card says what the fences look like and why, with 「改用 Fluent」 and
//!   「保留 Liquid Glass」, once per player (`live_wallpaper::offer_live_wallpaper_card`). It
//!   waits while another card is up, and an offer takes its place like a tip's; it then comes
//!   back at a later wallpaper check.
//!
//! - Windows shows its desktop icons while fences hold some of the same files (the setting
//!   switched to 显示, a start, a drop into a fence): one card, once ever, says that the two
//!   icons are one file, with 「隐藏 Windows 桌面图标」 and 「保持显示」 (`offer_icons_twice`).
//!   It waits while another card is up, and leaves when the Windows icons are hidden.
//!
//! - a first start that found the layout of an earlier copy (the Store edition, a ZIP copy
//!   started with `--portable`) offers it once, in place of the first tip, with 「接着用」 and
//!   「不用」 (`found_layout.rs`); the tips follow unless the layout was taken over.
//!
//! None of them shows under a test script or `--exit-after`. What was shown is kept in
//! `notices.json` beside config.json.

use super::*;

/// Kept beside config.json, so each test instance has its own.
const FILE: &str = "notices.json";
/// The what's-new notice of this build: bumped when a release brings one of its own
/// (1: 0.3.0, 2: 0.5.2, 3: 0.5.7). A first start records it as seen, so new users get the tips
/// instead. The test `the_whats_new_card_is_about_this_release` fails once the workspace version
/// is past the release it is about.
const WHATS_NEW: u32 = 3;
/// The what's-new notice: its title, its text and its button.
const WHATS_NEW_TITLE: &str = "右键菜单可以换成 Windows 11 样式";
const WHATS_NEW_TEXT: &str = "剪切、复制、重命名、共享、删除变成一排按钮，图标和 Windows 11 自己的菜单一样。不喜欢的话，可以在“设置”→“常规”→“菜单样式”里换回来。";
const WHATS_NEW_BUTTON: &str = "换成 Windows 11 样式";
/// The settings page element the 对话框跳转 notice scrolls to.
const DIALOG_JUMP_DEMO: &str = "dialogJumpDemo";

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    whats_new: u32,
    /// The 对话框跳转 offer was shown.
    dialog_jump_offered: bool,
    /// 功能提示 shown: 收起, 在桌面显示此文件夹, the rule offer.
    roll_tip_shown: bool,
    folder_tip_shown: bool,
    rule_tip_shown: bool,
    /// The version whose update card the user saw (it is not shown again).
    update_card: String,
    /// The version whose card showed while nobody was there, and when (unix seconds): it is
    /// offered once more a day later.
    update_card_unseen: String,
    update_card_unseen_at: i64,
    /// The live wallpaper players whose card was answered, closed or timed out
    /// (`LiveNote::key`): it does not come again for them.
    live_wallpaper_told: Vec<String>,
    /// The card that says the fences' files show on the Windows desktop too was shown.
    icons_twice_shown: bool,
    /// The card that says how hidden fences come back was shown (`offer_hide_tip`).
    hide_tip_shown: bool,
    /// The undo cards that were shown (`first_undo_card`): each kind shows once.
    undo_delete_shown: bool,
    undo_rules_shown: bool,
    undo_desktops_shown: bool,
    /// The card that offers an earlier copy's layout was shown (`found_layout.rs`).
    found_layout_offered: bool,
    /// 「接着用」 took this layout over, and the configuration with it is not in the file yet
    /// (the save failed: another program holds config.json, the disk is full). The next
    /// start then finds the first start's configuration and offers the layout again.
    found_layout_unsaved: Option<pecofence_core::found_layout::Candidate>,
}

/// What the update card did for which version (kept in `notices.json`; the app keeps a copy
/// in memory, so a failed write cannot bring the card back in the same run).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct UpdateCardRecord {
    pub seen: String,
    pub unseen: String,
    pub unseen_at: i64,
}

/// 功能提示: the roll-up tip shows once this many fences with their own window hold items
/// (「桌面」, tabs and tool fences not counted; a first start makes three).
const ROLL_TIP_FENCES: usize = 4;
/// 功能提示: opens of one folder item before the folder tip.
pub(super) const FOLDER_TIP_OPENS: u32 = 3;
/// 功能提示: files of one extension dragged into one fence before the rule tip.
const RULE_TIP_FILES: u32 = 3;

/// The notice in `App::welcome`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Welcome {
    /// The first start's tip at this index of `App::tips`.
    Tip(usize),
    WhatsNew,
    /// 对话框跳转 offered for this dialog, to go to this folder.
    DialogJump {
        dialog: isize,
        dir: PathBuf,
    },
    /// 对话框跳转 was switched on by the offer.
    DialogJumpOn,
    /// 功能提示: fences roll up.
    RollTip,
    /// 功能提示: a double-click on the desktop has hidden the fences for the first time; how
    /// they come back.
    HideTip,
    /// 功能提示: `dir`, opened from `fence` again and again (`name` as the fence shows it), can
    /// be shown on the desktop.
    FolderTip {
        fence: FenceId,
        dir: PathBuf,
        name: String,
    },
    /// 功能提示: a rule for `ext` files (`.pdf`) into `fence`, where `count` of them were dragged.
    RuleTip {
        fence: FenceId,
        ext: String,
        count: u32,
    },
    /// The item menu's 「以后把 .pdf 文件都放到这里」 made (`already`: found) the rule that
    /// sends files ending in `ext` to the fence named `fence`.
    RuleAdded {
        ext: String,
        fence: String,
        already: bool,
    },
    /// Liquid Glass fences are see-through panes: the picture of the live wallpaper played by
    /// `player` (None: one without a known name) cannot be read. `key` is what
    /// `notices.json` remembers the player by.
    LiveWallpaper {
        player: Option<&'static str>,
        key: String,
    },
    /// Windows shows its desktop icons while fences hold some of the same files (feedback
    /// #193, #236, #238): the card says that both icons are one file and offers to hide the
    /// Windows icons.
    IconsTwice,
    /// A first start found the layout of an earlier copy and offers to go on with it
    /// (`found_layout.rs`).
    FoundLayout(pecofence_core::found_layout::Candidate),
}

impl Welcome {
    /// The card's name in the usage statistics (`notice`).
    pub(super) fn usage_name(&self) -> &'static str {
        match self {
            Welcome::Tip(_) => "tip",
            Welcome::WhatsNew => "whats_new",
            Welcome::DialogJump { .. } => "dialog_jump_offer",
            Welcome::DialogJumpOn => "dialog_jump_on",
            Welcome::RollTip => "roll_tip",
            Welcome::HideTip => "hide_tip",
            Welcome::FolderTip { .. } => "folder_tip",
            Welcome::RuleTip { .. } => "rule_tip",
            Welcome::RuleAdded { .. } => "rule_added",
            Welcome::LiveWallpaper { .. } => "live_wallpaper",
            Welcome::IconsTwice => "icons_twice",
            Welcome::FoundLayout(_) => "found_layout",
        }
    }
}

/// What the card 「已添加整理规则」 says while 新项目出现在桌面时自动归类 is off (`{0}`: the
/// extension, `{1}`: the fence): how the rule gets applied now, by a way that exists. The tray
/// menu's entry is named only while the icon is there (「显示托盘图标」); with the icon hidden
/// it is 「立即应用」 on the page the card's own button opens.
fn rule_added_while_off(tray_icon: bool) -> &'static str {
    if tray_icon {
        "“新项目出现在桌面时自动归类”现在是关闭的：打开它，或从托盘菜单选“立即应用整理规则”，{0} 文件才会放进“{1}”。规则在“设置”→“整理规则”里修改。"
    } else {
        "“新项目出现在桌面时自动归类”现在是关闭的：打开它，或点“设置”→“整理规则”里的“立即应用”，{0} 文件才会放进“{1}”。规则也在那里修改。"
    }
}

/// What the roll-up tip waits for after a fence was made with its name box
/// (`App::roll_tip_waits`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RollTipWait {
    #[default]
    No,
    /// The fence fades in; its name box opens after that.
    Fade,
    /// The name box is open.
    NameBox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tip {
    Create,
    Hide,
    Peek,
    Tabs,
}

/// Debug builds: `PECOFENCE_TEST_SLOW_NOTICES_MS` makes every write of the notices' record
/// take that long, standing in for a disk that is busy right after a sign-in (the kit's
/// stress-perf M).
fn test_slow_notices() {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("PECOFENCE_TEST_SLOW_NOTICES_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

impl App {
    fn notices_path(&self) -> PathBuf {
        self.state
            .config_path()
            .parent()
            .unwrap_or(Path::new("."))
            .join(FILE)
    }

    fn load_notices(&self) -> Saved {
        // What was saved last and is not in the file yet (`save_notices`) comes first.
        let unwritten = (self.notices_unwritten.lock())
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        unwritten
            .or_else(|| std::fs::read(self.notices_path()).ok())
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
            .unwrap_or_default()
    }

    pub(super) fn load_update_card_record(&self) -> UpdateCardRecord {
        let saved = self.load_notices();
        UpdateCardRecord {
            seen: saved.update_card,
            unseen: saved.update_card_unseen,
            unseen_at: saved.update_card_unseen_at,
        }
    }

    /// The players the live wallpaper card was answered for.
    pub(super) fn load_live_card_told(&self) -> Vec<String> {
        self.load_notices().live_wallpaper_told
    }

    pub(super) fn save_update_card_record(&self, record: &UpdateCardRecord) {
        let mut saved = self.load_notices();
        saved.update_card = record.seen.clone();
        saved.update_card_unseen = record.unseen.clone();
        saved.update_card_unseen_at = record.unseen_at;
        self.save_notices(&saved);
    }

    /// Writes the notices' record on a thread of its own. The write ran on the UI thread, and
    /// a first start records itself here before its fences show: on a Windows 10 PC that had
    /// just signed in, with its disk busy, that kept the start for 759 ms. Writes go in the
    /// order they were asked for; until one is in the file, `load_notices` gives what it
    /// writes; the exit waits for the last one (`notices_written`).
    fn save_notices(&self, saved: &Saved) {
        let json = match serde_json::to_vec_pretty(saved) {
            Ok(json) => json,
            Err(error) => {
                tracing::warn!(%error, "notice state not saved");
                return;
            }
        };
        let path = self.notices_path();
        let lock = |unwritten: &std::sync::Mutex<Option<Vec<u8>>>, to: Option<Vec<u8>>| {
            *unwritten.lock().unwrap_or_else(|e| e.into_inner()) = to;
        };
        lock(&self.notices_unwritten, Some(json.clone()));
        let unwritten = self.notices_unwritten.clone();
        let earlier = self.notices_write.take();
        let (file, bytes) = (path.clone(), json.clone());
        let write = move || {
            if let Some(earlier) = earlier {
                let _ = earlier.join();
            }
            let started = Instant::now();
            test_slow_notices();
            // The first start records itself before the first configuration save made the
            // folder.
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let written = std::fs::write(&file, &bytes);
            // In the file now: the next read is the file's, unless a newer record waits.
            {
                let mut unwritten = unwritten.lock().unwrap_or_else(|e| e.into_inner());
                if unwritten.as_deref() == Some(&bytes[..]) {
                    *unwritten = None;
                }
            }
            let ms = started.elapsed().as_millis() as u64;
            match written {
                Err(error) => tracing::warn!(%error, "notice state not saved"),
                Ok(()) if ms >= 30 => {
                    tracing::info!(ms, "notice state saved on its own thread")
                }
                Ok(()) => {}
            }
        };
        match std::thread::Builder::new()
            .name("pecofence-notices".into())
            .spawn(write)
        {
            Ok(writing) => self.notices_write.set(Some(writing)),
            Err(_) => {
                // No thread: written here, as it was.
                lock(&self.notices_unwritten, None);
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(error) = std::fs::write(&path, json) {
                    tracing::warn!(%error, "notice state not saved");
                }
            }
        }
    }

    /// The notices' record is in its file: waited for at the exit, where the process ends
    /// right after (a card that showed once must not show again for a write that was cut).
    pub(super) fn notices_written(&self) {
        if let Some(writing) = self.notices_write.take() {
            let _ = writing.join();
        }
    }

    /// The undo cards (`undo.rs`) show once ever, each kind by itself: whether the card after
    /// `what` (as `undo_notice_due` names it) is the first of its kind. It counts as shown
    /// from this call on.
    pub(super) fn first_undo_card(&self, what: &str) -> bool {
        let mut saved = self.load_notices();
        let shown = match what {
            "fence deleted" => &mut saved.undo_delete_shown,
            "rules applied" => &mut saved.undo_rules_shown,
            _ => &mut saved.undo_desktops_shown,
        };
        let first = !std::mem::replace(shown, true);
        if first {
            self.save_notices(&saved);
        }
        first
    }

    /// The card that offers an earlier copy's layout was shown in this folder before.
    pub(super) fn found_layout_offered(&self) -> bool {
        self.load_notices().found_layout_offered
    }

    /// The layout that 「接着用」 took over in a run before without its save reaching the file.
    pub(super) fn unsaved_found_layout(&self) -> Option<pecofence_core::found_layout::Candidate> {
        self.load_notices().found_layout_unsaved
    }

    /// That card counts as shown: it does not come again, whatever the answer. With `unsaved`,
    /// the layout was taken over and waits for its save: until that is in the file (noted
    /// with `None` again), the next start offers it once more.
    pub(super) fn note_found_layout(
        &self,
        unsaved: Option<&pecofence_core::found_layout::Candidate>,
    ) {
        let mut saved = self.load_notices();
        saved.found_layout_offered = true;
        saved.found_layout_unsaved = unsaved.cloned();
        self.save_notices(&saved);
    }

    /// At startup: the tips on a first start (after the offer of an earlier copy's layout, when
    /// one was found), else the what's-new notice if this build has one the user has not seen.
    /// Under a test script only the record is kept.
    pub(super) fn offer_welcome(&mut self) {
        let mut saved = self.load_notices();
        let first_run = self.state.first_run;
        let found = self.found_layout.take();
        // What the what's-new notice offers is new to this user and possible on this PC.
        let compact = self.state.config.settings.menu_style == pecofence_core::MenuStyle::Compact;
        let forced = pecofence_platform::menu_w11::forced_classic().is_some();
        let offer = if let Some(found) = found {
            Some(Welcome::FoundLayout(found))
        } else if first_run {
            Some(Welcome::Tip(0))
        } else if saved.whats_new < WHATS_NEW && compact && !forced {
            Some(Welcome::WhatsNew)
        } else {
            None
        };
        tracing::info!(
            first_run,
            seen = saved.whats_new,
            current = WHATS_NEW,
            compact_menus = compact,
            forced,
            show = self.notices,
            offer = ?offer,
            "welcome notices"
        );
        // Once, whether or not it is clicked. Where the menus cannot have the look today (Windows
        // 10, a high-contrast theme) it is not used up.
        if saved.whats_new < WHATS_NEW && (first_run || !compact || !forced) {
            saved.whats_new = WHATS_NEW;
            self.save_notices(&saved);
        }
        if self.notices
            && let Some(offer) = offer
        {
            let found = matches!(offer, Welcome::FoundLayout(_));
            // The Store edition's question about the other of its two layouts goes to a user
            // who is not new: no tips follow it, and without the card the layout is kept at once.
            use pecofence_core::found_layout::Edition::{Shared, StoreOwn};
            let own = match &offer {
                Welcome::FoundLayout(found) if matches!(found.edition, StoreOwn | Shared) => {
                    Some(found.clone())
                }
                _ => None,
            };
            self.show_welcome(offer);
            if let Some(own) = own {
                if self.welcome.is_none() {
                    self.keep_store_layout(&own);
                }
            } else if found && self.welcome.is_some() {
                // Once, whatever the answer. The first tip waits for it.
                self.note_found_layout(None);
                self.displaced_tip = Some(Welcome::Tip(0));
            } else if found {
                self.show_welcome(Welcome::Tip(0));
            }
        }
    }

    /// The 对话框跳转 offer watches while the tool is off and was never offered.
    pub(super) fn sync_dialog_jump_offer(&self) {
        let on = self.notices
            && !self.state.config.settings.tools.dialog_jump
            && !self.load_notices().dialog_jump_offered;
        crate::dialog_jump::set_offering(on, self.control.hwnd());
    }

    /// `WM_APP_DIALOG_OFFER`: a file dialog to offer 对话框跳转 to.
    pub(super) fn offer_dialog_jump(&mut self) {
        let Some((dialog, dir)) = crate::dialog_jump::take_offer() else {
            return;
        };
        let mut saved = self.load_notices();
        if self.state.config.settings.tools.dialog_jump || saved.dialog_jump_offered {
            return;
        }
        if self.notice_showing() {
            // A later dialog gets the offer.
            tracing::info!("dialog jump offer: another notice is showing; not now");
            return;
        }
        self.show_welcome(Welcome::DialogJump {
            dialog: dialog.0 as isize,
            dir,
        });
        if self.welcome.is_some() {
            saved.dialog_jump_offered = true;
            self.save_notices(&saved);
            self.sync_dialog_jump_offer();
        }
    }

    /// The first start's tips: Peek's only while a shortcut opens it.
    fn tips(&self) -> Vec<Tip> {
        let peek = &self.state.config.settings.peek;
        let peek = self.peek_hotkey.is_some() || (peek.enabled && peek.double_ctrl);
        [Tip::Create, Tip::Hide, Tip::Peek, Tip::Tabs]
            .into_iter()
            .filter(|t| *t != Tip::Peek || peek)
            .collect()
    }

    /// Title, body and button of the card `which` (None: a tip that does not exist).
    fn welcome_texts(&self, which: &Welcome) -> Option<(String, String, &'static str)> {
        use pecofence_core::i18n::{format, text};
        Some(match which {
            Welcome::WhatsNew => (
                text(WHATS_NEW_TITLE).to_string(),
                text(WHATS_NEW_TEXT).to_string(),
                text(WHATS_NEW_BUTTON),
            ),
            Welcome::DialogJump { dir, .. } => {
                let name = dir.file_name().map_or_else(
                    || dir.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                (
                    format("让对话框跳到“{0}”？", std::slice::from_ref(&name)),
                    format(
                        "资源管理器里正开着“{0}”。PecoFence 可以让这个对话框跳过去，以后从资源管理器切回对话框时也会自动跳。",
                        &[name],
                    ),
                    text("跳过去并开启"),
                )
            }
            Welcome::DialogJumpOn => (
                text("对话框跳转已开启").to_string(),
                text(
                    "以后从资源管理器切回“打开/保存”对话框，对话框会自动跳到资源管理器里开着的文件夹。按 Ctrl+G 也能跳。不需要的话，可以在“设置”→“速览与搜索”里关闭。",
                )
                .to_string(),
                text("设置…"),
            ),
            Welcome::RollTip => {
                let roll = &self.state.config.settings.roll_up;
                let body = if roll.click_to_expand {
                    text("双击标题就只留一行标题，单击标题会展开。")
                } else if roll.hover_peek {
                    text("双击标题就只留一行标题，鼠标停在标题上会自动展开。")
                } else {
                    text("双击标题就只留一行标题，再双击一次就展开。")
                };
                (
                    text("栅栏多了可以收起").to_string(),
                    body.to_string(),
                    text("知道了"),
                )
            }
            // The body is the first-start tip's sentence (`Tip::Hide`).
            Welcome::HideTip => (
                text("栅栏已隐藏").to_string(),
                text("双击桌面空白处，所有栅栏都会隐藏。再双击一次，栅栏就回来。").to_string(),
                text("知道了"),
            ),
            Welcome::FolderTip { name, .. } => (
                text("把常用的文件夹放到桌面上").to_string(),
                format(
                    "你常从栅栏打开“{0}”。右键它 → 在桌面显示此文件夹，就能直接在桌面上浏览里面的文件。",
                    std::slice::from_ref(name),
                ),
                text("试一试"),
            ),
            Welcome::RuleTip { fence, ext, count } => {
                let title = self
                    .state
                    .fence(*fence)
                    .map(|f| self.state.display_title(f))
                    .unwrap_or_default();
                (
                    text("让新文件自动进来").to_string(),
                    format(
                        "你把 {0} 个 {1} 文件拖进了“{2}”。以后新的 {1} 文件也自动放到这里吗？",
                        &[count.to_string(), ext.clone(), title],
                    ),
                    text("添加规则"),
                )
            }
            Welcome::RuleAdded {
                ext,
                fence,
                already,
            } => (
                if *already {
                    text("规则已经存在").to_string()
                } else {
                    text("已添加整理规则").to_string()
                },
                if self.state.config.rules.keep_updated {
                    format(
                        "以后桌面上新出现的 {0} 文件会自动放进“{1}”。要修改或删除这条规则，打开“设置”→“整理规则”。",
                        &[ext.clone(), fence.clone()],
                    )
                } else {
                    format(
                        rule_added_while_off(self.state.config.settings.show_tray_icon),
                        &[ext.clone(), fence.clone()],
                    )
                },
                text("打开整理规则"),
            ),
            Welcome::LiveWallpaper { player, .. } => (
                text("Liquid Glass 换成了半透明玻璃").to_string(),
                match player {
                    Some(name) => format(
                        "栅栏现在是一块半透明的玻璃，壁纸从后面透出来。Windows 不让其他程序读取 {0} 的壁纸画面，清透玻璃的折射效果做不出来。Fluent 风格用不到壁纸画面。",
                        &[name.to_string()],
                    ),
                    None => text(
                        "栅栏现在是一块半透明的玻璃，壁纸从后面透出来。Windows 不让其他程序读取这种动态壁纸的画面，清透玻璃的折射效果做不出来。Fluent 风格用不到壁纸画面。",
                    )
                    .to_string(),
                },
                text("改用 Fluent"),
            ),
            Welcome::FoundLayout(found) => {
                use pecofence_core::found_layout::Edition;
                let saved = pecofence_platform::fileinfo::format_local_timestamp(found.saved);
                // The minute is enough: 2026-12-04 21:30.
                let saved = saved.get(..16).unwrap_or(&saved).to_string();
                let said = [found.fences.to_string(), saved, found.dir.clone()];
                let body = match found.edition {
                    Edition::Portable => pecofence_core::i18n::format(
                        "便携版里有一份布局：{0} 个栅栏，最后保存于 {1}。\n{2}\n要接着用吗？原来的文件夹保持原样。",
                        &said,
                    ),
                    Edition::Store => pecofence_core::i18n::format(
                        "微软商店版里有一份布局：{0} 个栅栏，最后保存于 {1}。\n{2}\n要接着用吗？原来的文件夹保持原样。",
                        &said,
                    ),
                    Edition::StoreOwn => pecofence_core::i18n::format(
                        "微软商店版现在和安装版共用一份布局。屏幕上是安装版的布局，它是最后保存的。\n商店版原来的布局有 {0} 个栅栏，最后保存于 {1}。\n要接着用商店版原来的吗？另一份会存为快照。",
                        &said,
                    ),
                    Edition::Shared => pecofence_core::i18n::format(
                        "微软商店版现在和安装版共用一份布局。屏幕上是商店版原来的布局，它是最后保存的。\n安装版的布局有 {0} 个栅栏，最后保存于 {1}。\n要接着用安装版的吗？另一份会存为快照。",
                        &said,
                    ),
                    Edition::Temp => pecofence_core::i18n::format(
                        "早先的版本把一份布局存在了临时文件夹里：{0} 个栅栏，最后保存于 {1}。\n{2}\n要接着用吗？原来的文件夹保持原样。",
                        &said,
                    ),
                };
                (
                    pecofence_core::i18n::text("找到了你之前的布局").to_string(),
                    body,
                    pecofence_core::i18n::text("接着用"),
                )
            }
            // With the full path, so that check-locales.py reads these texts.
            Welcome::IconsTwice => (
                pecofence_core::i18n::text("栅栏里的文件在桌面上也有图标").to_string(),
                pecofence_core::i18n::text(
                    "Windows 桌面图标现在是显示的，所以栅栏里的每个文件在桌面上还有一个图标。两个图标是同一个文件，没有多出一份。想让文件只显示在栅栏里，就隐藏 Windows 桌面图标。",
                )
                .to_string(),
                pecofence_core::i18n::text("隐藏 Windows 桌面图标"),
            ),
            Welcome::Tip(i) => {
                let i = *i;
                let tips = self.tips();
                let &tip = tips.get(i)?;
                let (name, body) = match tip {
                    Tip::Create => (
                        text("新建栅栏"),
                        text(
                            "在桌面空白处按住鼠标拖出一个框，松开后点框旁边出现的“新建栅栏”。文件还在原来的位置。",
                        )
                        .to_string(),
                    ),
                    Tip::Hide => (
                        text("隐藏栅栏"),
                        text("双击桌面空白处，所有栅栏都会隐藏。再双击一次，栅栏就回来。")
                            .to_string(),
                    ),
                    Tip::Peek => (
                        text("速览和搜索"),
                        match self.peek_hotkey {
                            Some(h) => format(
                                "按 {0}，所有栅栏会显示在窗口前面。这时直接打字，就能搜索栅栏里的图标，按 Enter 打开。",
                                &[super::peek::peek_hotkey_label(h)],
                            ),
                            None => text(
                                "快速按两下 Ctrl，所有栅栏会显示在窗口前面。这时直接打字，就能搜索栅栏里的图标，按 Enter 打开。",
                            )
                            .to_string(),
                        },
                    ),
                    Tip::Tabs => (
                        text("合成标签页"),
                        text("把一个栅栏拖到另一个栅栏的标题上，两个栅栏就合成一个，用标签切换。")
                            .to_string(),
                    ),
                };
                let title = format(
                    "小技巧 {0}/{1}：{2}",
                    &[
                        (i + 1).to_string(),
                        tips.len().to_string(),
                        name.to_string(),
                    ],
                );
                let last = i + 1 == tips.len();
                let action = if last {
                    // The button opens the manual: "Manual" alone also reads as "by hand" in
                    // English, Spanish, Portuguese, French and Italian.
                    text("小技巧\x04使用手册")
                } else {
                    text("下一条")
                };
                (title, body, action)
            }
        })
    }

    /// The tip that follows when card `which` got `event` (「下一条」 on a tip that is not the
    /// last one).
    pub(super) fn next_tip(
        &self,
        which: &Welcome,
        event: crate::notice::NoticeEvent,
    ) -> Option<usize> {
        match which {
            Welcome::Tip(i)
                if event == crate::notice::NoticeEvent::Action && i + 1 < self.tips().len() =>
            {
                Some(i + 1)
            }
            _ => None,
        }
    }

    /// 「下一条」 on a tip card: the card stays where it is and takes tip `next`'s texts. A
    /// card that cannot take them goes and a new one comes, as before.
    pub(super) fn show_next_tip(&mut self, notice: crate::notice::Notice, next: usize) {
        let which = Welcome::Tip(next);
        let swapped = self
            .welcome_texts(&which)
            .is_some_and(|(title, body, action)| {
                notice
                    .set_content(&title, &body, action, crate::notice::locale())
                    .map_err(|error| tracing::warn!(%error, "tip card did not take the next tip"))
                    .is_ok()
            });
        tracing::info!(notice = %welcome_kind(&which), swapped, "next tip on the same card");
        if swapped {
            self.welcome = Some((notice, which));
        } else {
            // Gone before the new card registers its window class.
            drop(notice);
            self.show_welcome(which);
        }
    }

    /// The display language changed: the card on screen takes its texts again. It stayed in
    /// the old language (an English tip under fences named in Chinese) until its button was
    /// pressed. A card with two buttons keeps its texts: `set_content` knows one button.
    pub(super) fn retext_welcome_card(&mut self) {
        let Some((notice, which)) = self.welcome.as_ref() else {
            return;
        };
        if matches!(
            which,
            Welcome::FolderTip { .. }
                | Welcome::RuleTip { .. }
                | Welcome::LiveWallpaper { .. }
                | Welcome::IconsTwice
                | Welcome::FoundLayout(_)
        ) {
            return;
        }
        let Some((title, body, action)) = self.welcome_texts(which) else {
            return;
        };
        let taken = notice
            .set_content(&title, &body, action, crate::notice::locale())
            .map_err(|error| tracing::warn!(%error, "card did not take the new language"))
            .is_ok();
        tracing::info!(notice = %welcome_kind(which), taken, "card on screen in the new language");
    }

    pub(super) fn show_welcome(&mut self, which: Welcome) {
        use pecofence_core::i18n::text;
        let Some((title, body, action)) = self.welcome_texts(&which) else {
            return;
        };
        let kind = welcome_kind(&which);
        // The two offers can be turned down; the roll-up tip only informs. The live wallpaper
        // card names both looks.
        let secondary = match which {
            Welcome::FolderTip { .. } | Welcome::RuleTip { .. } | Welcome::FoundLayout(_) => {
                Some(text("不用"))
            }
            Welcome::LiveWallpaper { .. } => Some(text("保留 Liquid Glass")),
            Welcome::IconsTwice => Some(pecofence_core::i18n::text("保持显示")),
            _ => None,
        };
        let locale = crate::notice::locale();
        // The card whose button brought this one up takes the new texts where it stands: the
        // old card went and the new one faded in from nothing, a blink at the same place. (A
        // card with two buttons is made anew.)
        if let Some(notice) = self.answered_card.take() {
            if secondary.is_none()
                && notice
                    .set_content(&title, &body, action, locale)
                    .map_err(
                        |error| tracing::warn!(%error, "answered card did not take the next card"),
                    )
                    .is_ok()
            {
                tracing::info!(notice = %kind, "welcome notice shown on the card just answered");
                self.welcome = Some((notice, which));
                return;
            }
            notice.leave();
        }
        let avoid = self.notice_avoid_rects();
        let shown = match which {
            // The tips share one card (`show_next_tip`): it is as tall as the tallest of them
            // from the start, so 「下一条」 changes the texts and not the card's size.
            Welcome::Tip(_) => {
                let tallest = (0..self.tips().len())
                    .filter_map(|i| self.welcome_texts(&Welcome::Tip(i)))
                    .filter_map(|(t, b, a)| crate::notice::card_height(&t, &b, a, locale).ok())
                    .fold(0.0, f32::max);
                tracing::debug!(tallest, "tip cards: one height for all");
                crate::notice::Notice::show_reserving(
                    &self.ctx, &title, &body, action, tallest, locale, &avoid,
                )
            }
            _ => crate::notice::Notice::show_with(
                &self.ctx, &title, &body, action, secondary, locale, &avoid,
            ),
        };
        match shown {
            Ok(notice) => {
                tracing::info!(notice = %kind, "welcome notice shown");
                self.welcome = Some((notice, which));
            }
            Err(error) => tracing::warn!(%error, notice = %kind, "welcome notice not shown"),
        }
    }

    /// The welcome notice `which` was clicked, closed or timed out.
    pub(super) fn on_welcome_notice(&mut self, which: Welcome, event: crate::notice::NoticeEvent) {
        tracing::info!(notice = %welcome_kind(&which), ?event, "welcome notice answered");
        if let Welcome::LiveWallpaper { key, .. } = &which {
            // Whatever the answer (a button, ×, the timeout): not again for this player.
            let mut saved = self.load_notices();
            if !saved.live_wallpaper_told.contains(key) {
                saved.live_wallpaper_told.push(key.clone());
                self.save_notices(&saved);
            }
            self.live_card_told = Some(saved.live_wallpaper_told);
        }
        if event != crate::notice::NoticeEvent::Action {
            if let Welcome::FoundLayout(found) = &which {
                self.keep_store_layout(found);
            }
            return;
        }
        match which {
            Welcome::Tip(i) if i + 1 < self.tips().len() => self.show_welcome(Welcome::Tip(i + 1)),
            Welcome::Tip(_) => self.open_manual(),
            Welcome::WhatsNew => {
                let mut new = self.state.config.settings.clone();
                new.menu_style = pecofence_core::MenuStyle::Windows11;
                self.apply_settings(new, "what's-new card");
            }
            Welcome::DialogJumpOn => self.open_settings_page("peek", Some(DIALOG_JUMP_DEMO)),
            Welcome::RuleAdded { .. } => self.open_settings_page("rules", None),
            Welcome::DialogJump { dialog, dir } => {
                let mut new = self.state.config.settings.clone();
                new.tools.dialog_jump = true;
                self.apply_settings(new, "dialog jump offer");
                crate::dialog_jump::jump_to(HWND(dialog as *mut core::ffi::c_void), dir);
                self.show_welcome(Welcome::DialogJumpOn);
            }
            Welcome::RollTip | Welcome::HideTip => {}
            Welcome::FolderTip { fence, dir, .. } => {
                // Beside the fence it was opened from, as 在桌面显示此文件夹 places it.
                let (x, y) = self.window_for(fence).map_or_else(
                    || {
                        let p = window::cursor_pos();
                        (p.x, p.y)
                    },
                    |w| {
                        let r = w.rect();
                        (r.right, r.top)
                    },
                );
                self.create_portal(dir, x, y, Some(fence));
            }
            Welcome::RuleTip { fence, ext, .. } => {
                self.add_ext_rule(fence, &ext, self.control.hwnd())
            }
            Welcome::LiveWallpaper { .. } => {
                // Pressed in the seconds before the next wallpaper check takes an outdated
                // card away: the look it offered to replace is not on screen any more.
                if let Some(reason) = self.live_card_outdated() {
                    tracing::info!(
                        reason,
                        "live wallpaper card: its button was pressed on an outdated card; the look stays"
                    );
                    return;
                }
                // As the Fluent tile of the settings page does: a theme file goes too.
                let mut new = self.state.config.settings.clone();
                new.theme_style = pecofence_core::ThemeStyle::Fluent;
                new.custom_theme = None;
                self.apply_settings(new, "live wallpaper card");
            }
            Welcome::FoundLayout(found) => self.take_over_found_layout(&found),
            Welcome::IconsTwice => {
                // As 「隐藏」 of Settings › 常规 › Windows 桌面图标.
                let mut new = self.state.config.settings.clone();
                new.hide_real_icons = true;
                self.apply_settings(new, "icons twice card");
            }
        }
    }

    /// Windows shows its desktop icons and fences on screen hold some of the same files, so
    /// each of those files is there twice: one card, once ever, says so and offers to hide the
    /// Windows icons. `what`: the moment it is looked at (the start, the icons switched in
    /// Settings or from the tray menu, a drop into a fence, another card gone). While another
    /// card is up or Windows takes no notifications (a full-screen program) it waits for the
    /// next such moment. The card on screen leaves as soon as the icons are hidden.
    pub(super) fn offer_icons_twice(&mut self, what: &'static str) {
        if self.state.config.settings.hide_real_icons {
            if let Some((notice, _)) = self.welcome.take_if(|(_, w)| *w == Welcome::IconsTwice) {
                tracing::info!(
                    what,
                    "icons twice card leaves: the Windows icons are hidden"
                );
                notice.leave();
            }
            return;
        }
        if !self.notices {
            return;
        }
        let windows_icons = !pecofence_platform::shell_icons::desktop_icons_hidden();
        // 「桌面」 counts while it shows beside the Windows icons.
        let hidden = self.state.hidden_fences();
        let in_fences: usize = (self.state.fences().iter())
            .filter(|f| f.holds_items() && !hidden.contains(&f.id))
            .map(|f| f.items.len())
            .sum();
        let mut saved = self.load_notices();
        let other_card = self.notice_showing();
        let accepts = pecofence_platform::store::user_accepts_notifications();
        let show =
            windows_icons && in_fences > 0 && !saved.icons_twice_shown && !other_card && accepts;
        tracing::info!(
            what,
            windows_icons,
            in_fences,
            seen = saved.icons_twice_shown,
            other_card,
            accepts,
            show,
            "icons twice card due"
        );
        if !show {
            return;
        }
        self.show_welcome(Welcome::IconsTwice);
        if self.welcome.is_some() {
            saved.icons_twice_shown = true;
            self.save_notices(&saved);
            // A full-screen program that starts takes it away, like the rating card.
            window::set_timer(self.control.hwnd(), rating::TIMER_RATING_WATCH, 1000);
        }
    }

    /// 功能提示 may show a card now: switched on, not a test run, no other card on screen.
    /// An offer for what the user just did (the rule, the folder) takes the place of a tip
    /// (a first-start tip, the roll-up tip), which only informs: the offer's moment may not
    /// come again (three files of one kind are dragged into a new fence while a tip is up).
    /// The tip comes back: a first-start tip once the offer has been answered
    /// (`resume_displaced_tip`), the roll-up tip with the next fence the user makes.
    fn feature_tip_allowed(&mut self, what: &'static str) -> bool {
        let on = self.state.config.settings.feature_tips;
        // Another card besides the tip (the undo card, the update or the rating card) keeps
        // the offer away in any case: the tip then stays. It used to leave first, the offer
        // did not show, and the first-start tips did not come back in that run.
        let others = self.notices().count() > usize::from(self.welcome.is_some());
        if what != "roll"
            && self.notices
            && on
            && !others
            && matches!(
                self.welcome,
                Some((
                    _,
                    Welcome::RollTip | Welcome::Tip(_) | Welcome::LiveWallpaper { .. }
                ))
            )
            && let Some((notice, tip)) = self.welcome.take()
        {
            tracing::info!(
                what,
                tip = %welcome_kind(&tip),
                "feature offer takes the place of a tip, which comes back later"
            );
            notice.leave();
            // The live wallpaper card comes back by itself at a later wallpaper check.
            if !matches!(tip, Welcome::LiveWallpaper { .. }) {
                self.displaced_tip = Some(tip);
            }
        }
        let other_card = self.notice_showing();
        let allowed = self.notices && on && !other_card;
        tracing::info!(
            what,
            notices = self.notices,
            on,
            other_card,
            allowed,
            "feature tip due"
        );
        allowed
    }

    /// A card was answered or has left: the first-start tip that an offer took the place of
    /// comes back where the tips stopped, once no other card of this kind is up (the card
    /// 「已添加整理规则」 after 「添加规则」 goes first).
    pub(super) fn resume_displaced_tip(&mut self) {
        if self.welcome.is_none()
            && let Some(Welcome::Tip(i)) = self.displaced_tip
        {
            self.displaced_tip = None;
            tracing::info!(tip = i, "the first-start tip comes back after the offer");
            self.show_welcome(Welcome::Tip(i));
        }
    }

    /// After a fence was made with its name box (`create_fence_with_rename`): the roll-up tip
    /// comes when the name has been typed. A card that came up beside the box the moment the
    /// fence appeared took the eye off the name. `after_fade`: the box opens once the fence
    /// has faded in.
    pub(super) fn offer_roll_tip_after_name(&mut self, after_fade: bool) {
        self.roll_tip_waits = if after_fade {
            RollTipWait::Fade
        } else if crate::rename::active_target().is_some() {
            RollTipWait::NameBox
        } else {
            RollTipWait::No
        };
        tracing::debug!(waits = ?self.roll_tip_waits, "roll tip after a new fence");
        if self.roll_tip_waits == RollTipWait::No {
            self.offer_roll_tip();
        }
    }

    /// The new fence has faded in and its name box is open, or it got none (see
    /// `begin_rename_after_fade`): the roll-up tip goes on waiting for the box, or shows.
    pub(super) fn roll_tip_after_fade(&mut self) {
        if self.roll_tip_waits != RollTipWait::Fade {
            return;
        }
        if crate::rename::active_target().is_some() {
            self.roll_tip_waits = RollTipWait::NameBox;
        } else {
            self.roll_tip_waits = RollTipWait::No;
            tracing::debug!("roll tip: the new fence got no name box");
            self.offer_roll_tip();
        }
    }

    /// A name box may have closed (`Command::RenameFence`, or `Command::RedrawAll` for Esc):
    /// the roll-up tip that waited for it shows.
    pub(super) fn roll_tip_after_name_box(&mut self) {
        if self.roll_tip_waits == RollTipWait::NameBox && crate::rename::active_target().is_none() {
            self.roll_tip_waits = RollTipWait::No;
            tracing::debug!("roll tip: the name box of the new fence closed");
            self.offer_roll_tip();
        }
    }

    /// After the user made a fence: the roll-up tip once there are [`ROLL_TIP_FENCES`].
    pub(super) fn offer_roll_tip(&mut self) {
        let fences = self
            .state
            .host_fences()
            .iter()
            .filter(|f| f.tool.is_none() && f.kind != FenceKind::Inbox)
            .count();
        if fences < ROLL_TIP_FENCES {
            return;
        }
        let mut saved = self.load_notices();
        // An offer took its place the last time: it shows once more.
        let again = matches!(self.displaced_tip, Some(Welcome::RollTip));
        if (saved.roll_tip_shown && !again) || !self.feature_tip_allowed("roll") {
            return;
        }
        self.show_welcome(Welcome::RollTip);
        if self.welcome.is_some() {
            if again {
                self.displaced_tip = None;
            }
            tracing::info!(fences, "roll tip shown");
            saved.roll_tip_shown = true;
            self.save_notices(&saved);
        }
    }

    /// A double-click on the bare desktop has just hidden the fences (feedback #339: "all of
    /// the fences disappeared", with nothing on screen saying where they went): the first
    /// time ever, one card says how they come back. Like the other 功能提示 it follows that
    /// switch and waits for the next such double-click while another card is up; a
    /// first-start tip gives way to it and comes back after it.
    pub(super) fn offer_hide_tip(&mut self) {
        let mut saved = self.load_notices();
        if saved.hide_tip_shown || !self.feature_tip_allowed("hide") {
            return;
        }
        self.show_welcome(Welcome::HideTip);
        if matches!(self.welcome, Some((_, Welcome::HideTip))) {
            tracing::info!("hide tip shown");
            saved.hide_tip_shown = true;
            self.save_notices(&saved);
        }
    }

    /// The fences show again: the card that said how leaves.
    pub(super) fn hide_tip_leaves(&mut self) {
        if let Some((notice, _)) = self.welcome.take_if(|(_, w)| *w == Welcome::HideTip) {
            tracing::info!("hide tip leaves: the fences show again");
            notice.leave();
            self.resume_displaced_tip();
        }
    }

    /// After a folder item (or a shortcut to a folder) opened in Explorer from `from`: the
    /// folder tip once it was opened [`FOLDER_TIP_OPENS`] times and no folder fence shows it.
    pub(super) fn offer_folder_tip(&mut self, item: ItemId, from: FenceId, dir: &Path) {
        let Some((opens, name)) = self
            .state
            .item(item)
            .map(|it| (it.open_count, it.display_name.clone()))
        else {
            return;
        };
        if opens < FOLDER_TIP_OPENS {
            return;
        }
        let shown = self.state.fences().iter().any(|f| {
            self.state.portal_root(f.id).is_some_and(|p| {
                p.to_string_lossy()
                    .eq_ignore_ascii_case(&dir.to_string_lossy())
            })
        });
        let mut saved = self.load_notices();
        tracing::info!(
            opens,
            shown,
            seen = saved.folder_tip_shown,
            "folder tip: folder opened"
        );
        if shown || saved.folder_tip_shown || !self.feature_tip_allowed("folder") {
            return;
        }
        self.show_welcome(Welcome::FolderTip {
            fence: from,
            dir: dir.to_path_buf(),
            name,
        });
        if self.welcome.is_some() {
            saved.folder_tip_shown = true;
            self.save_notices(&saved);
        } else {
            // The offer's card could not be made: the tip it took the place of comes back.
            self.resume_displaced_tip();
        }
    }

    /// The fence and file names of a drag and drop that the rule tip counts: a queued
    /// `MoveItems` (from another fence) or `ExternalDrop` (from Explorer). A paste calls the
    /// handler directly and is not counted.
    pub(super) fn tip_drop(&self, cmd: &Command) -> Option<(FenceId, Vec<String>)> {
        if !self.notices || !self.state.config.settings.feature_tips {
            return None;
        }
        let file_name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
        // (A share may not answer: there a name with an extension counts as a file.)
        let is_file = |p: &PathBuf| match crate::state::on_share(p) {
            true => p.extension().is_some(),
            false => !p.is_dir(),
        };
        match cmd {
            Command::MoveItems { items, to, .. } => Some((
                *to,
                items
                    .iter()
                    .filter_map(|id| self.state.item(*id))
                    .filter(|it| !it.is_folder && !it.is_namespace())
                    .filter_map(|it| it.path().and_then(|p| file_name(Path::new(p))))
                    .collect(),
            )),
            Command::ExternalDrop {
                paths, to, mode, ..
            } if *mode != TransferMode::Link => Some((
                *to,
                paths
                    .iter()
                    .filter(|p| is_file(p))
                    .filter_map(|p| file_name(p))
                    .collect(),
            )),
            _ => None,
        }
    }

    /// Files the user dragged into `to` (from another fence or from Explorer): the rule tip
    /// once [`RULE_TIP_FILES`] of one extension went into one fence that the rules do not
    /// already fill with them. Shortcuts and folders are left out: one rule for every `.lnk`
    /// would take all of them.
    pub(super) fn note_tip_drag(&mut self, to: FenceId, names: &[String]) {
        let target_ok = self
            .state
            .fence(to)
            .is_some_and(|f| f.kind == FenceKind::Virtual && f.tool.is_none());
        if !target_ok {
            return;
        }
        let mut due = None;
        for name in names {
            let ext = pecofence_core::rules::ext_of(name);
            if ext.is_empty() || ext == ".lnk" || ext == ".url" {
                continue;
            }
            let facts = pecofence_core::ItemFacts {
                file_name: name.clone(),
                ..Default::default()
            };
            let routed_here = matches!(
                self.state.config.rules.evaluate(&facts),
                pecofence_core::rules::Decision::Route { target: Target::Fence(id), .. } if id == to
            );
            if routed_here {
                continue;
            }
            let count = self.tip_drags.entry((to, ext.clone())).or_default();
            *count += 1;
            if *count >= RULE_TIP_FILES {
                due = Some((ext, *count));
            }
        }
        let Some((ext, count)) = due else {
            return;
        };
        let mut saved = self.load_notices();
        tracing::info!(
            count,
            seen = saved.rule_tip_shown,
            "rule tip: files dragged into a fence"
        );
        if saved.rule_tip_shown || !self.feature_tip_allowed("rule") {
            return;
        }
        self.show_welcome(Welcome::RuleTip {
            fence: to,
            ext,
            count,
        });
        if self.welcome.is_some() {
            saved.rule_tip_shown = true;
            self.save_notices(&saved);
        } else {
            self.resume_displaced_tip();
        }
    }

    /// The manual in the UI language; English lives at the site root.
    pub(super) fn open_manual(&self) {
        self.open_manual_at("");
    }

    /// The manual in the UI language at `anchor` (「写法说明」 opens `#write-scripts`).
    pub(super) fn open_manual_at(&self, anchor: &str) {
        let tag = pecofence_core::i18n::language().tag();
        let dir = if tag == "en" {
            String::new()
        } else {
            format!("{tag}/")
        };
        let url = format!("https://pecofence.jiang.jp/{dir}manual/{anchor}");
        tracing::info!(%url, "opening the manual");
        super::items::open_detached(url, None, "manual", |_| ());
    }
}

/// The notice's kind for the log (without the folder of an offer).
fn welcome_kind(which: &Welcome) -> String {
    match which {
        Welcome::Tip(i) => format!("Tip({i})"),
        Welcome::WhatsNew => "WhatsNew".into(),
        Welcome::DialogJump { dialog, .. } => format!("DialogJump(dialog={dialog})"),
        Welcome::DialogJumpOn => "DialogJumpOn".into(),
        Welcome::RollTip => "RollTip".into(),
        Welcome::HideTip => "HideTip".into(),
        Welcome::FolderTip { .. } => "FolderTip".into(),
        Welcome::RuleTip { count, .. } => format!("RuleTip(count={count})"),
        Welcome::RuleAdded { already, .. } => format!("RuleAdded(already={already})"),
        Welcome::LiveWallpaper { key, .. } => format!("LiveWallpaper({key})"),
        Welcome::IconsTwice => "IconsTwice".into(),
        Welcome::FoundLayout(found) => format!("FoundLayout({:?})", found.edition),
    }
}

#[cfg(test)]
mod tests {
    use super::{WHATS_NEW_BUTTON, WHATS_NEW_TEXT, WHATS_NEW_TITLE, rule_added_while_off};
    use pecofence_core::i18n::{Language, SUPPORTED, catalog};

    /// A release with a new minor version (0.6.0) brings new features, and the people who
    /// update to it should hear of them once. When this fails, write that release's card in
    /// this file: `WHATS_NEW_TITLE`, `WHATS_NEW_TEXT` (short plain Chinese) and
    /// `WHATS_NEW_BUTTON` with their translations in the locale files, what the button does in
    /// `on_welcome_notice`, when it is offered in `offer_welcome`, the release here, and
    /// `WHATS_NEW` plus one so that the card shows. A release without anything to tell only
    /// moves the release here.
    #[test]
    fn the_whats_new_card_is_about_this_release() {
        const ABOUT: &str = "0.5";
        let version = env!("CARGO_PKG_VERSION");
        let release = version
            .rsplit_once('.')
            .map_or(version, |(release, _patch)| release);
        assert_eq!(release, ABOUT, "the what's-new card still tells of {ABOUT}");
        // The card's texts in every language (the locale check does not read this file).
        for &language in SUPPORTED {
            if language == Language::SimplifiedChinese {
                continue;
            }
            let texts = catalog(language);
            for key in [WHATS_NEW_TITLE, WHATS_NEW_TEXT, WHATS_NEW_BUTTON] {
                assert!(texts.contains_key(key), "{}: {key}", language.tag());
            }
        }
    }

    /// With 「显示托盘图标」 off there is no tray menu to choose from: the card names the
    /// button of the 整理规则 page, in every language (a text without a translation would show
    /// in Chinese, and one that is the old text's translation would still name the tray).
    #[test]
    fn the_rule_card_names_the_tray_menu_only_while_the_icon_is_there() {
        let (shown, hidden) = (rule_added_while_off(true), rule_added_while_off(false));
        assert!(shown.contains("托盘菜单"));
        assert!(!hidden.contains("托盘") && hidden.contains("“立即应用”"));
        for &language in SUPPORTED {
            if language == Language::SimplifiedChinese {
                continue;
            }
            let texts = catalog(language);
            let hidden_text = texts
                .get(hidden)
                .unwrap_or_else(|| panic!("{}", language.tag()));
            let apply_now = texts
                .get("立即应用")
                .unwrap_or_else(|| panic!("{}", language.tag()));
            assert!(
                hidden_text.contains(apply_now.as_str()) && Some(hidden_text) != texts.get(shown),
                "{}: {hidden_text}",
                language.tag()
            );
        }
    }
}
