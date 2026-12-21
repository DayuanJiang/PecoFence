//! A web plugin's media keys (`permissions.mediakeys`): the keyboard's play/pause, next, previous
//! and stop keys (also sent by many mice and headsets) for the page that asks with
//! `pf.mediakeys(true)`. PecoFence's browser leaves them alone (`HardwareMediaKeyHandling` is
//! off: the pages share one browser, so the keys cannot go to some of them only), so they are
//! taken here as global hotkeys while a page asks, and each press reaches that page as the event
//! `mediakey` (`playpause`, `next`, `prev` or `stop`). The keys go back to other programs' players
//! as soon as the page gives them back, goes, or stops.

use super::*;
use pecofence_platform::hotkey;

/// What a key is called in the event, by hotkey id from `FIRST_ID`.
const KEYS: [(u32, &str); 4] = [
    (hotkey::VK_MEDIA_PLAY_PAUSE, "playpause"),
    (hotkey::VK_MEDIA_NEXT_TRACK, "next"),
    (hotkey::VK_MEDIA_PREV_TRACK, "prev"),
    (hotkey::VK_MEDIA_STOP, "stop"),
];

const FIRST_ID: i32 = 10;

/// The `WM_HOTKEY` ids of the media keys.
pub(super) const ID_RANGE: std::ops::Range<i32> = FIRST_ID..FIRST_ID + KEYS.len() as i32;

/// The media keys taken now: which fence's page has them, and the hotkey ids registered.
#[derive(Default)]
pub(super) struct MediaKeys {
    owner: Option<FenceId>,
    registered: Vec<i32>,
}

/// The name of the key behind hotkey `id`.
fn key_name(id: i32) -> Option<&'static str> {
    KEYS.get(usize::try_from(id - FIRST_ID).ok()?)
        .map(|(_, name)| *name)
}

impl App {
    /// `pf.mediakeys(on)` of fence `fence`'s page (its manifest was checked): the page takes the
    /// keys, or gives them back when it has them. The last page that took them has them.
    pub(super) fn set_media_keys(&mut self, fence: FenceId, on: bool) {
        let keys = &mut self.web_pages.media_keys;
        match (on, keys.owner) {
            (true, _) => keys.owner = Some(fence),
            (false, Some(owner)) if owner == fence => keys.owner = None,
            _ => {}
        }
        self.sync_media_keys();
    }

    /// Takes the keys while a page that asked for them is there, gives them back when none is.
    /// Called when a page asks or goes, and with the housekeeping. The page of a hidden tab
    /// keeps them while it runs (`background`: its music plays on).
    pub(super) fn sync_media_keys(&mut self) {
        let here = |app: &Self, fence: FenceId| {
            app.window_for(fence)
                .and_then(|w| w.web_of(fence))
                .is_some_and(|web| web.plugin.mediakeys && web.runs())
        };
        let owner = self.web_pages.media_keys.owner;
        let owner = owner.filter(|f| here(self, *f));
        self.web_pages.media_keys.owner = owner;
        let hwnd = self.control.hwnd();
        let keys = &mut self.web_pages.media_keys;
        if owner.is_some() && keys.registered.is_empty() {
            for (index, (vk, name)) in KEYS.iter().enumerate() {
                let id = FIRST_ID + index as i32;
                if hotkey::register(hwnd, id, hotkey::mods::NOREPEAT, *vk) {
                    keys.registered.push(id);
                } else {
                    tracing::warn!(key = name, "media key already taken by another program");
                }
            }
            tracing::info!(
                keys = keys.registered.len(),
                "media keys taken for a plugin page"
            );
        } else if owner.is_none() && !keys.registered.is_empty() {
            for id in std::mem::take(&mut keys.registered) {
                hotkey::unregister(hwnd, id);
            }
            tracing::info!("media keys given back");
        }
    }

    /// A media key was pressed (`WM_HOTKEY`): the page that has the keys gets the event.
    pub(super) fn media_key_pressed(&mut self, id: i32) {
        let (Some(name), Some(owner)) = (key_name(id), self.web_pages.media_keys.owner) else {
            return;
        };
        self.web_event(owner, "mediakey", serde_json::json!(name));
        // The page went since it asked: the keys are not its any more.
        self.sync_media_keys();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_by_hotkey_id() {
        assert_eq!(key_name(FIRST_ID), Some("playpause"));
        assert_eq!(key_name(FIRST_ID + 1), Some("next"));
        assert_eq!(key_name(FIRST_ID + 2), Some("prev"));
        assert_eq!(key_name(FIRST_ID + 3), Some("stop"));
        assert_eq!(key_name(FIRST_ID + 4), None);
        assert_eq!(key_name(1), None);
        assert!(ID_RANGE.contains(&FIRST_ID) && !ID_RANGE.contains(&(FIRST_ID + 4)));
        // None of the ids the other hotkeys of the control window use (1 to 5).
        const { assert!(ID_RANGE.start > 5 && ID_RANGE.end < launch::HOTKEY_PLUGIN_FIRST) };
    }
}
