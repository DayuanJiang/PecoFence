//! The checker on plugins that show containers (PecoFence 0.5.8): the floor of
//! `minPecoFence`, a container PecoFence would not show, clicks on the rows inside one.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

/// Runs the checker for five seconds (its shortest run) on a plugin with this `minPecoFence` and `main.js`: what
/// it printed and its run.json.
fn run(case: &str, min: &str, main: &str) -> (String, Value) {
    let dir: PathBuf = std::env::temp_dir().join(format!("pf-check-{}-{case}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "id": "probe", "version": "1.0.0", "api": 1, "layer": "light", "name": { "en": "Probe" },
        "description": { "en": "A test." }, "author": "someone", "minPecoFence": min,
        "permissions": {},
    });
    std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("main.js"), main).unwrap();
    let result = dir.join("run.json");
    let out = Command::new(env!("CARGO_BIN_EXE_pecofence-plugin-check"))
        .arg(&dir)
        .args(["--seconds", "5", "--json"])
        .arg(&result)
        .output()
        .unwrap();
    let json = std::fs::read_to_string(&result).unwrap_or_default();
    std::fs::remove_dir_all(&dir).unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        serde_json::from_str(&json).unwrap_or_default(),
    )
}

const CARD: &str = "{ id: 'card', style: { flexDirection: 'column', padding: 8 }, \
                    children: [{ text: 'in the card' }, { text: 'a button', id: 'inner' }] }";

#[test]
fn a_container_shown_for_a_moment_under_the_floor_fails() {
    // The plain view comes at once after it: only the calls as they are made tell.
    let main = format!(
        "pf.on('start', () => {{ pf.show({{ rows: [{CARD}] }}); pf.show({{ rows: [{{ text: 'plain' }}] }}); }});"
    );
    let (out, json) = run("floor", "0.5.7", &main);
    assert!(
        out.contains("minPecoFence must say 0.5.8 (it says 0.5.7)"),
        "{out}"
    );
    assert!(out.trim_end().ends_with("RESULT: FAIL"), "{out}");
    assert_eq!(json["viewsWithContainer"], 1, "{json}");
}

#[test]
fn a_container_at_the_floor_passes_and_the_rows_inside_it_are_clicked() {
    let main = format!(
        "let last = 'none';
         const view = () => pf.show({{ rows: [{{ text: last }}, {CARD}] }});
         pf.on('start', view);
         pf.on('click', (e) => {{ if (e.id === 'inner') {{ last = 'clicked inner'; view(); }} }});"
    );
    let (out, json) = run("clicks", "0.5.8", &main);
    assert!(out.trim_end().ends_with("RESULT: PASS"), "{out}");
    assert!(out.contains("views with a container:"), "{out}");
    assert_eq!(
        json["lastView"]["rows"][0]["text"], "clicked inner",
        "{json}"
    );
    assert_eq!(json["containersNotShown"], json!({}), "{json}");
}

#[test]
fn a_container_that_pecofence_would_not_show_fails() {
    let main = "pf.on('start', () => pf.show({ rows: [{ style: { gap: 4 }, children: [
                    { cells: [{ text: 'a', id: 'a' }] }] }] }));";
    let (out, json) = run("refused", "0.5.8", main);
    assert!(out.contains("FAIL: a container is not shown: "), "{out}");
    assert!(out.trim_end().ends_with("RESULT: FAIL"), "{out}");
    assert_eq!(
        json["containersNotShown"].as_object().map(|o| o.len()),
        Some(1),
        "{json}"
    );
}

#[test]
fn a_plain_view_under_the_floor_passes_as_before() {
    let main = "pf.on('start', () => pf.show({ rows: [{ text: 'plain', id: 'a' }] }));";
    let (out, json) = run("plain", "0.5.0", main);
    assert!(out.trim_end().ends_with("RESULT: PASS"), "{out}");
    assert!(!out.contains("container"), "{out}");
    assert_eq!(json["viewsWithContainer"], 0, "{json}");
}
