# Usage statistics

PecoFence sends usage statistics to the PecoFence service. They show which features people use
and in which order, and whether the program starts and runs well, so that the work on PecoFence
goes where the use is.

The statistics are on by default. To switch them off, open **Settings › About** and turn off
**Help improve PecoFence** (CLI: `pecofence-cli settings set usageStats false`). Setup has the
same choice on its options page at a first installation.

## What a report holds

There is one report per installation and day. PecoFence sends a day's report once, after the day
has ended: at its next start, or within an hour after the date changes while it runs. A day
that could not be sent is tried again at the next start or day change, and dropped when it is
more than seven days old. On the first day of an installation the report also goes out once, 30
minutes after the start.

```json
{ "v": 1, "id": "5f0c2a9e7b1d4c38a6e0f1b2c3d4e5f6", "day": "2026-11-14",
  "app": "0.5.0", "edition": "installer", "windows": "10.0.26200", "language": "zh-CN",
  "settings": { "theme": "dark", "hideRealIcons": true, "customTheme": "unset" },
  "state": { "fences": 6, "tabs": 2, "portals": 1, "smart": 0, "tools": 1, "rules": 5, "items": 73 },
  "health": { "startupMs": 420, "memoryMB": 31, "crashed": false, "cutOff": false },
  "events": [ [32400, "start", "at_sign_in"], [32655, "hotkey", "peek"], [32671, "launch_item"] ] }
```

| Part | What it is |
|---|---|
| `id` | A random number made at the first start. It stands for this installation; nothing on your PC goes into it. |
| `day` | The local date of the report. |
| `app`, `edition` | The PecoFence version, and whether it is the Store, installer or ZIP edition (and portable). |
| `windows`, `language` | The Windows build and PecoFence's display language. |
| `settings` | The settings that are a switch, a choice from a list or a number, under their names in `config.json`. A setting that holds text (a theme file, a font, a shortcut, a tint colour) appears only as `"set"` or `"unset"`; a ready-made theme of 主题风格 is a choice from a list and appears by its name (`"customTheme": "builtin:warm"`). |
| `state` | How many fences, tabs, folder fences, smart fences, tool fences, rules and items there are. |
| `health` | The most memory the program held that day. On a day PecoFence was started also how long the last start took, and whether the run before a start of that day crashed (`crashed`: its log says so, or the watchdog had to start PecoFence again) or was cut off: it hung and was ended, was ended from Task Manager, or the power went (`cutOff`). After such a run, [three words](#how-a-run-ended) say how it ended. Version 0.4.0 counts both as `crashed`. |
| `events` | What was used that day, in order: the second of the day, a name from the list below, and for some names a second word. At most 2,000 a day. |

Between uploads the reports wait in `usage.json`, in `%LOCALAPPDATA%\PecoFence` (beside the
configuration for the portable edition). The file is written when PecoFence exits and at most
every five minutes while it runs.

## How a run ended

When a start finds that the run before it crashed or was cut off, `health` gets up to three
words about that run, read from its diagnostic log (from version 0.5.2). Each is one of the
words listed here: never the name of a module, a path or a line of the log. When several
starts of a day find such a run, the words are those of the last one.

- `crashKind`: `panic` (PecoFence stopped at an error in its own code), `exception` (Windows
  ended it, after an access violation for example) or `hang` (it had stopped answering inside
  another program's module and ended itself to start again). Left out when only the exit code
  told of the crash.
- `crashIn`, whose code the crash was in: `pecofence`, `windows`, or `other` for a module of
  another program that loads into PecoFence (a menu extension, an input method).
- `stoppedIn`, where the log stops, the first of these that applies: `session_end` (Windows
  had announced the end of the session), `exiting` (PecoFence had begun to quit), `startup`
  (the start was not done), `shell_menu` (while Windows' menu for a file was built),
  `command` (inside another action of the program), `not_responding` (the program had
  stopped answering outside such an action), `asleep` (the PC had gone to sleep and the log
  has nothing after that), else `running`.

`startupMs`, `crashed`, `cutOff` and these words are only in the report of a day on which
PecoFence was started. Up to version 0.5.1 a run that went on past midnight repeated the day
before in every later report, and the report of the day of an update could keep what the
older version had written.

## What is never sent

- File names, paths, fence titles, note texts, search words and anything else you typed.
- The keys of your shortcuts and the names of your themes.
- Anything about the feedback form.

The service ([`services/usage`](../services/usage/README.md)) does not store the IP address a
report came from, and deletes reports after 180 days.

## Switching it off

Switching the statistics off stops the recording at once and deletes `usage.json`, and the
number of the installation with it. Switched on again, the installation gets a new number.
Importing a configuration or restoring a backup does not move the switch.

## Event names

An event says that something was used. It does not say which file or fence it was used on, and
it is recorded when the action was asked for, also when the action then failed. The names come
from a few central places of the program:

- **`start`** with `at_sign_in`, `by_hand`, `after_update` or `after_crash`; **`exit`**.
- **`hotkey`** with `peek`, `double_ctrl`, `dialog_jump` or `windows_desktop`.
- **`update`**, when the ZIP edition's own update left something to do, with `not_undone`
  (a failed update could not put every old file back; the next start tries again) or
  `stepped_back` (the new version did not get through its first minute twice and the old one
  was put back).
- **`dialog_jump`**, when 对话框跳转 sends an Open / Save dialog to a folder, with how it was
  asked for: `on_return` (back in the dialog from Explorer or a folder fence), `fence_press`
  (a folder fence pressed with the dialog in front), `ctrl_g` or `offer` (its offer card was
  taken). Version 0.4.0 records only Ctrl+G, as `hotkey`.
- **`notice`**, when a card in the corner was clicked or went away, with the card and how:
  `undo`, `tip`, `whats_new`, `dialog_jump_offer`, `dialog_jump_on`, `roll_tip`, `folder_tip`,
  `rule_tip`, `rule_added`, `hide_tip` (from 0.5.7: the card that says how fences hidden by a
  double-click come back), `live_wallpaper`, `icons_twice` (from 0.5.2: the card that says a
  fence's files also have an icon on the Windows desktop), `found_layout` (from 0.5.6: the card
  of a first start that offers the layout of an earlier copy, and the Store edition's one
  question about the layout it kept in its package folder), `update`, `update_failed` (the card after the
  ZIP edition could not update itself) or `rating`, then `.action` (clicked),
  `.dismissed` (closed, or left until it went) or `.declined` (its 「不用」 button); for
  example `update.action`. A rating card that was left until it went, or that a full-screen
  program took away, is `rating.timeout` from 0.5.2 (it comes again later; `rating.dismissed`
  is then its × alone). Version 0.4.0 records `notice` alone.
- **`tray`** with `click` (the icon) or `menu` (its menu was opened).
- **`menu`**, when an entry of a menu was chosen, with `tray`, `fence`, `item`, `columns`,
  `search_row` or `right_drag`.
- **`settings.page`** with `general`, `layout`, `fences`, `rules`, `peek`, `tools` or `about`.
- **`settings.set`**, when the settings window changed a setting, with the setting's name
  (never its value): `rules` for the rules, or one of `language`, `theme`, `menu_color`, `menu_style`, `theme_style`, `fence_corners`, `label_size`,
  `custom_theme`, `label_color`, `title_align`, `tab_bar`, `icon_size`, `new_fences`, `quick_hide.enabled`,
  `roll_up.hover_peek`, `roll_up.click_to_expand`, `roll_up.hover_speed`, `roll_up.roll_speed`, `roll_up.dock_wait_ms`, `roll_up.dock_slide_ms`,
  `roll_up.title_on_hover`, `roll_up.hide_inactive_scrollbar`, `roll_up.push_neighbors`,
  `roll_up.switch_tab_on_hover`, `roll_up.hide_count_and_chevron`, `roll_up.compact_rolled`,
  `zoom.enabled`, `show_desktop`,
  `hide_real_icons`, `keep_icons_hidden`, `hide_inbox_when_icons_shown`, `offer_new_fence`, `desktop_menu_new_fence`, `keep_in_desktop_peek`,
  `per_desktop_fences`, `feature_tips`, `undo_notices`, `idle_opacity`, `auto_check_updates`,
  `show_tray_icon`,
  `snapping.enabled`, `snapping.gap_px`, `snapping.one_pixel_gap`, `snapping.size_to_cells`, `snapping.guide_lines`, `snapping.allow_overlap`,
  `zorder`, `autostart`, `peek.enabled`, `peek.dim`, `peek.double_ctrl`, `peek.show_search`, `peek.custom_hotkey`,
  `windows_desktop_hotkey`, `icons.tint_rgb`, `icons.tint_strength`, `icons.chameleon`,
  `icons.shortcut_arrows`, `tools.enabled`, `tools.clock_seconds`, `tools.dialog_jump`,
  `tools.allow_system`,
  `tools.everything`.
- **`settings.fence`**, when the settings window changed an option of a fence, with the
  option's name (never its value): `title`, `icon_size`, `spacing`, `spacing_px`, `icon_align`,
  `auto_height`, `locked`, `expand_upward`, `dock`, `exclude_from_quick_hide`, `opacity`, `tint`,
  `tint_title_only`, `tab_color`, `title_color`, `title_size`, `text_size`, `title_on_hover`,
  `transparent_on_hover`, `layout`, `sort`, `sort_order` (`reverse` up to 0.5.6), `group_by_date`, `folders_first`, `blend_icons`,
  `label_lines`, `open_folders_inside`, `portal_navigate`, `portal_title_icon`,
  `hide_when_empty`, `desktop_layout`, `free_placement`, `note_text`, `script_path`,
  `script_interval`, `smart_folder`, `smart_match`, `smart_subfolders`, `smart_within_days`,
  `smart_conditions`, `smart_name`, `smart_everything`, `smart_limit`, `virtual_desktops`,
  `dock_top`, `new_fences` or `new_fences_default` when 「用于新栅栏」 or its 恢复默认 was pressed,
  `apply_to_all` or `apply_to_all_undo` when 「应用到所有栅栏」 or its 撤销 set
  options of several fences, and `batch` or `batch_undo` when one option was changed for
  several fences that are edited together, or that change was undone (a `batch` also counts
  the option's name, as a change of one fence does).
- **`plugin_install`**, for an install or an update of a plugin that was asked for on
  Settings › 小工具, with the plugin and how far it got: `<plugin>.started` (安装 or 更新插件
  was clicked and the warning opened), then `<plugin>.done`, or `<plugin>.failed.` and why:
  `refused` (the warning was closed without its OK), `network` (a file did not come),
  `check` (a file was not the reviewed one) or `other`; for example `notes.started`,
  `notes.failed.network`. A start with nothing after it: the settings window was closed at
  the warning, or the plugin was uninstalled or taken down during the download.
- **`plugin_update`** with the plugin, when an update installed by itself;
  **`plugin_uninstall`** with the plugin; **`plugin_fence`**, when a fence of an installed
  plugin was added, with `<plugin>.menu` (新建便签, 新建小工具) or `<plugin>.page`
  (添加到桌面 on Settings › 小工具; the fence an install adds itself is part of `done`).
- **`plugin_store`**, when the store's list could not be read while the settings window was
  open, with `offline` (no address answered with it) or `unverified` (it came and did not
  pass its check). Recorded once per start.

  In these five (from version 0.5.2) a plugin is named by its id in the store, such as
  `notes`, `clock` or `todo`, with `-` written `_`. A plugin the store's signed list
  does not have (one put into the plugins folder by hand) is recorded as `unlisted`. No file
  name and no error text is recorded.
- **`cli`**, for a request of `pecofence-cli` that changed something, with the method:
  `fences.create`, `fences.delete`, `fences.rename`, `fences.refresh`, `fences.set_bounds`,
  `fences.move_to_monitor`, `fences.set_option`, `fences.fit`, `fences.roll`, `fences.dock_top`,
  `fences.merge`, `fences.detach`, `fences.set_visible`, `items.move`, `items.rename`,
  `settings.patch`, `rules.set`, `rules.add`, `rules.remove`, `rules.enable`, `rules.move`,
  `rules.apply`, `snapshots.save`, `snapshots.restore`, `snapshots.delete`, `config.import`,
  `backups.restore`.
- **A command of the program**, one name for each thing a click, a key or a drop asks it to do:
  `fence_dropped` (a fence was moved), `toggle_roll_up`, `toggle_view` (the view button of a
  title row), `fit_to_content`, `commit_expanded`,
  `launch_item`, `run_as_admin`, `move_items`, `reorder_items`, `drop_into_folder`, `drag_out_finished`,
  `portal_enter`, `portal_up`, `portal_forward`, `open_portal_folder`, `focus_next_fence`,
  `merge_fence`, `set_column_widths`, `switch_tab`, `detach_tab`, `cancel_detach`,
  `reorder_tab`, `move_items_to_inbox`, `external_drop`, `external_url_drop`, `shell_drop`,
  `header_menu`, `fence_menu`, `item_menu` (a menu was opened), `clipboard_verb`, `paste`,
  `new_folder`, `step_icon_size`, `item_properties`, `refresh_fence`, `rename_fence`,
  `edit_fence_name`, `rename_item`, `rename_item_commit`, `rename_item_invalid`,
  `delete_items`, `delete_fence`, `new_fence`, `new_fence_from_desktop_menu` (chosen in the menu
  of a right-click on Windows' desktop, in the Microsoft Store edition), `new_note`, `new_clock`,
  `open_smart_editor`, `open_fence_filter`, `fence_filter_closed`,
  `clear_fence_filter`, `edit_note`, `note_edited`, `toggle_note_line`, `move_note_line`,
  `open_note_link`, `note_edit_menu`, `script_row_clicked`, `empty_action_clicked`,
  `new_fence_rect`, `desktop_spill_clicked`, `marquee_offer`, `cancel_cut`, `toggle_peek`,
  `end_peek`,
  `peek_search_step`, `peek_search_page`, `peek_search_open`, `peek_search_open_row`,
  `peek_search_open_folder`, `peek_search_actions`, `peek_search_row_menu`, `apply_rules_now`,
  `open_settings`, `open_options_for_fence`, `sort_column`, `card_keys` (F6: the keyboard
  goes to a card in the corner), `undo`, and for a plugin's fence `plugin_drop` (something
  was dropped on it), `plugin_drag_ended` (a drag out of one of its rows ended) and
  `plugin_line_closed` (its text box was closed).

Not recorded: what the program does by itself (redrawing, raising a fence that was clicked,
taking a search result), what a plugin's page asks for (its `pf.*` calls, its notifications,
its reloads), what happens many times during one drag or one turn of the wheel or while the
pointer moves over a plugin's rows, and every typed character and move of the caret in a note.
Resizing a fence and the buttons of the settings window are not recorded either. Versions
0.5.0 and 0.5.1 recorded six of these (`web_call`, `web_notification`, `start_web_fence`,
`fence_ink_changed`, `plugin_hover`, `rolled_width_stale`), which could use up a day's 2,000
events.
