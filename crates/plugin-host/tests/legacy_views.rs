//! The recorded views of today's plugins (scripts/wintest/assets/legacy-views) are read as
//! they were before containers: every field a row had then, by a hash of its values, against
//! the list kept in legacy-views.txt (made at 88cfa13f with PF_WRITE_GOLDEN=1).

use pecofence_plugin_host::view::{self, Row, View};
use std::fmt::Write;
use std::path::PathBuf;

/// A row's input by the fields it had before containers (a drop-down's choices came later), as
/// its `Debug` text was then.
struct OldInput<'a>(&'a Option<view::Input>);

impl std::fmt::Debug for OldInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some(i) = self.0 else {
            return f.write_str("None");
        };
        write!(
            f,
            "Some(Input {{ kind: {:?}, id: {:?}, value: {:?}, placeholder: {:?}, lines: {:?}, max: {:?} }})",
            i.kind, i.id, i.value, i.placeholder, i.lines, i.max
        )
    }
}

/// A menu by the fields its entries had before containers (submenus came later), as its `Debug`
/// text was then.
struct OldMenu<'a>(&'a [view::MenuItem]);

impl std::fmt::Debug for OldMenu<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let old = |m: &view::MenuItem| {
            format!(
                "MenuItem {{ id: {:?}, title: {:?}, checked: {:?}, disabled: {:?}, separator: {:?} }}",
                m.id, m.title, m.checked, m.disabled, m.separator
            )
        };
        let all: Vec<String> = self.0.iter().map(old).collect();
        write!(f, "[{}]", all.join(", "))
    }
}

/// A row's drawing by the fields its steps had before containers (SVG's shapes came later), as
/// its `Debug` text was then.
struct OldCanvas<'a>(&'a Option<view::Canvas>);

impl std::fmt::Debug for OldCanvas<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some(c) = self.0 else {
            return f.write_str("None");
        };
        let old = |s: &view::Step| {
            format!(
                "Step {{ line: {:?}, rect: {:?}, circle: {:?}, text: {:?}, image: {:?}, at: {:?}, color: {:?}, fill: {:?}, width: {:?}, radius: {:?}, size: {:?}, bold: {:?} }}",
                s.line,
                s.rect,
                s.circle,
                s.text,
                s.image,
                s.at,
                s.color,
                s.fill,
                s.width,
                s.radius,
                s.size,
                s.bold
            )
        };
        let steps: Vec<String> = c.draw.iter().map(old).collect();
        write!(
            f,
            "Some(Canvas {{ height: {:?}, draw: [{}] }})",
            c.height,
            steps.join(", ")
        )
    }
}

/// A row's chart by the fields it had before containers (Chart.js's configuration came later),
/// as its `Debug` text was then.
struct OldChart<'a>(&'a Option<view::Chart>);

impl std::fmt::Debug for OldChart<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some(c) = self.0 else {
            return write!(f, "None");
        };
        write!(
            f,
            "Some(Chart {{ values: {:?}, color: {:?}, height: {:?} }})",
            c.values, c.color, c.height
        )
    }
}

/// A row's pieces by the fields they had before containers (a piece's click and style came
/// later), as their `Debug` text was then.
struct OldSpans<'a>(&'a [view::Span]);

impl std::fmt::Debug for OldSpans<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let old = |s: &view::Span| {
            format!(
                "Span {{ text: {:?}, color: {:?}, bold: {:?} }}",
                s.text, s.color, s.bold
            )
        };
        let all: Vec<String> = self.0.iter().map(old).collect();
        write!(f, "[{}]", all.join(", "))
    }
}

/// A row's cells by the fields they had before containers (`appearance` came later), as their
/// `Debug` text was then.
struct OldCells<'a>(&'a [view::Cell]);

impl std::fmt::Debug for OldCells<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let old = |c: &view::Cell| {
            format!(
                "Cell {{ id: {:?}, text: {:?}, icon: {:?}, tip: {:?}, color: {:?}, bold: {:?}, check: {:?}, checked: {:?}, slider: {:?}, image: {:?}, height: {:?}, width: {:?}, align: {:?}, fill: {:?}, under: {:?}, blur: {:?}, hover: {:?}, wheel: {:?} }}",
                c.id,
                c.text,
                c.icon,
                c.tip,
                c.color,
                c.bold,
                c.check,
                c.checked,
                c.slider,
                c.image,
                c.height,
                c.width,
                c.align,
                c.fill,
                c.under,
                c.blur,
                c.hover,
                c.wheel
            )
        };
        let all: Vec<String> = self.0.iter().map(old).collect();
        write!(f, "[{}]", all.join(", "))
    }
}

/// Every field a row had before containers, as text.
fn row(r: &Row) -> String {
    let a = (
        &r.text,
        &r.short,
        &r.size,
        r.bold,
        &r.color,
        &r.icon,
        &r.tip,
        &r.id,
        OldSpans(&r.spans),
        r.blur,
        r.todo,
        r.separator,
    );
    let b = (
        OldCells(&r.cells),
        &r.image,
        r.height,
        r.progress,
        OldChart(&r.chart),
        OldCanvas(&r.canvas),
        OldInput(&r.input),
        &r.pane,
        &r.follow,
        OldMenu(&r.menu),
        &r.hover,
        r.wheel,
    );
    format!("{a:?} {b:?} {:?}", r.drag)
}

fn dump(v: &View, dropped: &[String]) -> String {
    let mut out = format!("{:?} {:?} {:?}", OldMenu(&v.menu), v.caption, dropped);
    for r in &v.rows {
        let _ = write!(out, "\n{}", row(r));
    }
    out
}

/// FNV-1a, 64 bits: the same on every machine and toolchain.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[test]
fn recorded_views_read_as_before() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let views = here.join("../../scripts/wintest/assets/legacy-views/views");
    let mut names: Vec<_> = (std::fs::read_dir(&views).expect("the recorded views"))
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    names.sort();
    assert!(names.len() >= 60, "{} recorded views", names.len());
    let mut lines = String::new();
    for path in &names {
        let json = std::fs::read_to_string(path).expect("a recorded view");
        let (view, dropped) = view::read(&json).expect("a view that reads");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let plain = |r: &Row| r.children.is_none() && r.style.is_none() && r.refused.is_none();
        assert!(view.rows.iter().all(plain), "{name}: no container in it");
        let _ = writeln!(
            lines,
            "{name} {} {:016x}",
            view.rows.len(),
            fnv(&dump(&view, &dropped))
        );
    }
    let golden = here.join("tests/legacy-views.txt");
    if std::env::var_os("PF_WRITE_GOLDEN").is_some() {
        std::fs::write(&golden, &lines).expect("the list written");
    }
    let kept = std::fs::read_to_string(&golden).expect("tests/legacy-views.txt");
    for (now, then) in lines.lines().zip(kept.replace('\r', "").lines()) {
        assert_eq!(now, then, "a recorded view reads differently");
    }
    assert_eq!(lines.lines().count(), kept.lines().count());
}
