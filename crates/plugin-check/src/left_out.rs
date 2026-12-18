//! What PecoFence leaves out of a view, for the plugin's author: a key it does not know, a
//! field of the wrong type, a style property or value it does not read. Each with its place
//! in the view and, where one is near, the name that was meant.
use host::view::{Canvas, Cell, Drag, Input, MenuItem, Row, STYLE_NAMES, SelectOption, Span};
use host::view::{Step, Style, View};
use pecofence_plugin_host as host;
use serde::Deserialize;
use serde::de::{DeserializeOwned, Error, Visitor, value};
use serde_json::{Value, json};

/// The names serde knows of `T`'s fields: what a derived struct hands its deserializer.
fn names<T: DeserializeOwned>() -> &'static [&'static str] {
    struct Asks<'a>(&'a mut &'static [&'static str]);
    impl<'de> serde::Deserializer<'de> for Asks<'_> {
        type Error = value::Error;
        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
            Err(Error::custom("asked for its names alone"))
        }
        fn deserialize_struct<V: Visitor<'de>>(
            self,
            _: &'static str,
            fields: &'static [&'static str],
            _: V,
        ) -> Result<V::Value, Self::Error> {
            *self.0 = fields;
            Err(Error::custom("asked for its names alone"))
        }
        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
            option unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier
            ignored_any
        }
    }
    let mut names: &[&str] = &[];
    let _ = T::deserialize(Asks(&mut names));
    names
}

/// A kind of object in a view: the key it stands under, the names it has, whether it reads.
type Kind = (&'static str, &'static [&'static str], fn(&Value) -> bool);

fn kind<T: DeserializeOwned>(key: &'static str) -> Kind {
    (key, names::<T>(), |v| T::deserialize(v).is_ok())
}

/// Names a web author writes that no spelling distance finds, and what PecoFence has for them.
const HABITS: [(&str, &str); 5] = [
    ("onclick", "\"id\", with pf.on(\"click\", ...)"),
    ("onchange", "\"id\", with pf.on(\"change\", ...)"),
    ("classname", "\"style\""),
    ("class", "\"style\""),
    ("background", "\"backgroundColor\""),
];

/// ": did you mean ...?" for `key`, when a habit or one of `names` is near it (at most two
/// letters off, and a third of its length), in any case and with CSS's dashes.
fn nearest<'a>(key: &str, names: impl Iterator<Item = &'a str>) -> String {
    let low = key.replace('-', "").to_lowercase();
    let habit = HABITS.iter().find(|h| h.0 == low).map(|h| h.1.to_string());
    let far = |n: &'a str| (strsim::levenshtein(&low, &n.to_lowercase()), n);
    let near = || {
        names
            .map(far)
            .filter(|f| f.0 <= 2 && f.0 * 3 <= low.len())
            .min()
    };
    let meant = habit.or_else(|| near().map(|(_, n)| format!("{n:?}")));
    meant.map_or(String::new(), |n| format!(": did you mean {n}?"))
}

/// What is left out of `value`, an object (or a list of them) under `key` at `path`.
fn walk(value: &Value, key: &str, path: &str, kinds: &[Kind], out: &mut Vec<(String, String)>) {
    if let Some(list) = value.as_array() {
        let each = list.iter().enumerate();
        return each.for_each(|(i, v)| walk(v, key, &format!("{path}[{i}]"), kinds, out));
    }
    let known = |key: &str| kinds.iter().find(|k| k.0 == key);
    let (Some((_, names, reads)), Some(fields)) = (known(key), value.as_object()) else {
        return;
    };
    for (k, v) in fields {
        let at = format!("{path}.{k}").trim_start_matches('.').to_string();
        if !names.contains(&k.as_str()) {
            let meant = nearest(k, names.iter().copied());
            out.push((at, format!("is not a name PecoFence knows{meant}")));
        } else if let (true, Ok(style)) = (k == "style", Style::deserialize(v)) {
            for name in style.unknown {
                let styles = || STYLE_NAMES.split_whitespace();
                let low = name.replace('-', "").to_lowercase();
                let what = match styles().any(|s| s.to_lowercase() == low) {
                    true => "has a value PecoFence does not read".to_string(),
                    false => {
                        "is not a property PecoFence reads".to_string() + &nearest(&name, styles())
                    }
                };
                out.push((format!("{at}.{name}"), what));
            }
        } else if known(k).is_some() && (v.is_array() || v.is_object()) {
            walk(v, k, &at, kinds, out);
        } else if !reads(&json!({ k: v })) {
            out.push((at, "is of the wrong type".into()));
        }
    }
}

/// What PecoFence leaves out of `view` (what a plugin gave `pf.show`): each place and what is
/// wrong there, then what its reader names beyond those (a rule of a view, a chart's key).
pub fn left_out(view: &Value) -> Vec<(String, String)> {
    let kinds = [
        kind::<View>(""),
        kind::<Row>("rows"),
        kind::<Row>("children"),
        kind::<Cell>("cells"),
        kind::<Span>("spans"),
        kind::<Input>("input"),
        kind::<SelectOption>("options"),
        kind::<Canvas>("canvas"),
        kind::<Step>("draw"),
        kind::<Step>("g"),
        kind::<MenuItem>("menu"),
        kind::<MenuItem>("submenu"),
        kind::<Drag>("drag"),
    ];
    let mut out = Vec::new();
    walk(view, "", "", &kinds, &mut out);
    let (_, dropped) = host::view::read(&view.to_string()).unwrap_or_default();
    for d in dropped {
        // A plain name (`cells.id`, `style.colour`) has its place above already.
        let name = d.rsplit('.').next().unwrap_or_default();
        let placed = |(at, _): &(String, String)| at.rsplit(['.', ']']).next() == Some(name);
        if !d.contains("(not an object)") && !out.iter().any(placed) {
            out.push((d, "is left out".into()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_thing_left_out_of_a_view_is_named_with_its_place_and_the_name_meant() {
        let view = json!({ "title": "t", "rows": [
            { "text": "a", "id": "a", "onClick": "x", "bold": "yes", "tip": "known" },
            { "cells": [{ "text": "b", "colour": "red", "id": 7 }] },
            { "style": { "colour": "red", "font-size": "big", "background": "red", "gap": 4 },
              "children": [{ "input": { "kind": "line", "readonly": true, "Placeholder": "p" }, "follow": "f" },
                { "spans": [{ "text": "s", "className": "c" }], "chart": { "values": [1], "kind": 1 } }] },
        ] });
        let found = left_out(&view);
        let line = |at: &str| {
            let what = found.iter().find(|(a, _)| a == at).map(|(_, w)| w.as_str());
            what.unwrap_or_else(|| panic!("{at} is missing in {found:?}"))
        };
        let meant = |at: &str| line(at).split_once(": did you mean ").map(|m| m.1);
        assert_eq!(line("title"), "is not a name PecoFence knows");
        let click = "\"id\", with pf.on(\"click\", ...)?";
        assert_eq!(meant("rows[0].onClick"), Some(click));
        assert_eq!(line("rows[0].bold"), "is of the wrong type");
        assert_eq!(meant("rows[1].cells[0].colour"), Some("\"color\"?"));
        assert_eq!(line("rows[1].cells[0].id"), "is of the wrong type");
        assert_eq!(meant("rows[2].style.colour"), Some("\"color\"?"));
        let value = "has a value PecoFence does not read";
        assert_eq!(line("rows[2].style.font-size"), value);
        let face = Some("\"backgroundColor\"?");
        assert_eq!(meant("rows[2].style.background"), face);
        let kid = "rows[2].children";
        let hint = meant(&format!("{kid}[0].input.Placeholder"));
        assert_eq!(hint, Some("\"placeholder\"?"));
        let class = meant(&format!("{kid}[1].spans[0].className"));
        assert_eq!(class, Some("\"style\"?"));
        // What the reader alone names: a rule of a view and a chart's key, each once.
        assert_eq!(line("follow (inside a container)"), "is left out");
        assert_eq!(line("chart.kind"), "is left out");
        assert_eq!(found.len(), 12, "{found:?}");
    }
}
