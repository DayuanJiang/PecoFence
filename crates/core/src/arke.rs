//! Arke's integration API (`docs/integration.md` of Koimsurai/Arke): the reply of the `state`
//! command lists every window with its tabs and panes. 对话框跳转 reads the folder of the active
//! pane of the active tab of the window used last.

use serde_json::Value;
use std::path::PathBuf;

/// The folder an Arke `state` reply names: the active pane of the active tab of the active
/// window. `None` when Arke has no window open, the pane shows no folder (This PC, Home, a
/// search, an archive, ...) or `json` is not a version 1 `state` reply.
pub fn state_folder(json: &str) -> Option<PathBuf> {
    let state: Value = serde_json::from_str(json).ok()?;
    if state.get("v")?.as_u64()? != 1 {
        return None;
    }
    let window = active(state.get("windows")?.as_array()?)?;
    let tab = active(window.get("tabs")?.as_array()?)?;
    let pane = active(tab.get("panes")?.as_array()?)?;
    let location = pane.get("location")?;
    if location.get("kind")?.as_str()? != "folder" {
        return None;
    }
    let path = location.get("path")?.as_str()?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The entry with `"active": true`; each level of the reply has exactly one.
fn active(items: &[Value]) -> Option<&Value> {
    items
        .iter()
        .find(|item| item.get("active").and_then(Value::as_bool) == Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_active_pane_of_the_active_tab_of_the_active_window() {
        let reply = r#"{
            "v": 1,
            "windows": [
                {
                    "hwnd": "0x111111", "active": false,
                    "tabs": [{ "active": true, "panes": [
                        { "active": true, "location": { "kind": "folder", "path": "C:\\Other" }, "selection": [] }
                    ]}]
                },
                {
                    "hwnd": "0x1A2B3C", "active": true,
                    "tabs": [
                        { "active": false, "panes": [
                            { "active": true, "location": { "kind": "folder", "path": "E:\\Old tab" }, "selection": [] }
                        ]},
                        { "active": true, "panes": [
                            { "active": false, "location": { "kind": "folder", "path": "E:\\Old pane" }, "selection": [] },
                            { "active": true, "location": { "kind": "folder", "path": "D:\\工作\\report" }, "selection": [] }
                        ]}
                    ]
                }
            ]
        }"#;
        assert_eq!(state_folder(reply), Some(PathBuf::from(r"D:\工作\report")));
    }

    #[test]
    fn a_pane_without_a_folder_gives_none() {
        for location in [
            r#"{ "kind": "home" }"#,
            r#"{ "kind": "search", "query": "report", "path": "C:\\docs" }"#,
            r#"{ "kind": "archive", "path": "C:\\a.zip", "inside": "" }"#,
            r#"{ "kind": "recycle_bin" }"#,
            r#"{ "kind": "remote", "url": "sftp://server/docs" }"#,
            r#"{ "kind": "folder" }"#,
            r#"{ "kind": "folder", "path": "" }"#,
        ] {
            let reply = format!(
                r#"{{"v":1,"windows":[{{"active":true,"tabs":[{{"active":true,"panes":[{{"active":true,"location":{location}}}]}}]}}]}}"#
            );
            assert_eq!(state_folder(&reply), None, "{location}");
        }
    }

    #[test]
    fn no_windows_or_no_active_entry_gives_none() {
        assert_eq!(state_folder(r#"{"v":1,"windows":[]}"#), None);
        let inactive = r#"{"v":1,"windows":[{"active":false,"tabs":[{"active":true,"panes":[{"active":true,"location":{"kind":"folder","path":"C:\\"}}]}]}]}"#;
        assert_eq!(state_folder(inactive), None);
        let no_tabs = r#"{"v":1,"windows":[{"active":true,"tabs":[]}]}"#;
        assert_eq!(state_folder(no_tabs), None);
    }

    #[test]
    fn errors_and_other_versions_give_none() {
        for reply in [
            "",
            "{",
            "[]",
            r#"{"v":1,"error":{"code":"unavailable","message":"Arke is not running"}}"#,
            r#"{"v":2,"windows":[{"active":true,"tabs":[{"active":true,"panes":[{"active":true,"location":{"kind":"folder","path":"C:\\"}}]}]}]}"#,
            r#"{"v":"1","windows":[]}"#,
            r#"{"v":1,"windows":{}}"#,
        ] {
            assert_eq!(state_folder(reply), None, "{reply}");
        }
    }
}
