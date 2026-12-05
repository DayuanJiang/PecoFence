mod model;
mod timeline;

use chrono::{Datelike, Local, NaiveDate};
use model::{Project, Projects};
use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

struct Draft {
    id: Option<u64>,
    name: String,
    start: String,
    end: String,
    confirm_delete: bool,
}

struct App {
    projects: Projects,
    draft: Option<Draft>,
    year: i32,
    error: Option<String>,
    data_dir: PathBuf,
    dark: bool,
    width: u32,
    chinese: bool,
}

fn main() {
    if let Err(error) = run() {
        println!("项目时间线无法启动：{}", clean(&error));
    }
}

fn run() -> Result<(), String> {
    let data_dir = match env::var_os("PECOFENCE_TIMELINE_DATA") {
        Some(path) => PathBuf::from(path),
        None => env::current_exe()
            .map_err(|e| e.to_string())?
            .parent()
            .ok_or("找不到组件目录")?
            .to_path_buf()
            .join("data"),
    };
    let mut app = App {
        projects: Projects::load(&data_dir.join("projects.json"))?,
        draft: None,
        year: Local::now().year(),
        error: None,
        data_dir,
        dark: env::var("PECOFENCE_THEME").map_or(true, |theme| theme != "light"),
        width: env::var("PECOFENCE_WIDTH")
            .ok()
            .and_then(|s| s.parse().ok())
            .filter(|width| *width > 0)
            .unwrap_or(280),
        chinese: env::var("PECOFENCE_LANGUAGE").map_or(true, |lang| lang.starts_with("zh")),
    };
    app.show()?;
    for action in io::stdin().lock().lines() {
        app.act(&action.map_err(|e| e.to_string())?);
        app.show()?;
    }
    Ok(())
}

impl App {
    fn text(&self, chinese: &'static str, english: &'static str) -> &'static str {
        if self.chinese { chinese } else { english }
    }

    fn act(&mut self, action: &str) {
        self.error = None;
        if let Ok(event) = serde_json::from_str::<serde_json::Value>(action)
            && event["type"] == "theme"
            && let Some(value) = event["value"].as_str()
        {
            self.dark = value == "dark";
            return;
        }
        if let Ok(event) = serde_json::from_str::<serde_json::Value>(action)
            && event["type"] == "size"
            && let Some(width) = event["width"].as_u64().filter(|width| *width > 0)
        {
            self.width = width.min(u32::MAX as u64) as u32;
            return;
        }
        match action {
            "previous" => self.year = (self.year - 1).max(1),
            "next" => self.year = (self.year + 1).min(9998),
            "add" => {
                let today = Local::now().date_naive().to_string();
                self.draft = Some(Draft {
                    id: None,
                    name: String::new(),
                    start: today.clone(),
                    end: today,
                    confirm_delete: false,
                });
            }
            "cancel" => self.draft = None,
            "delete" => {
                if let Some(draft) = &mut self.draft {
                    draft.confirm_delete = true
                }
            }
            "keep" => {
                if let Some(draft) = &mut self.draft {
                    draft.confirm_delete = false
                }
            }
            "delete-confirmed" => self.delete(),
            "save" => self.save(),
            _ if action.starts_with("edit:") => {
                if let Some(project) = action[5..]
                    .parse::<u64>()
                    .ok()
                    .and_then(|id| self.projects.items.iter().find(|p| p.id == id))
                {
                    self.draft = Some(Draft {
                        id: Some(project.id),
                        name: project.name.clone(),
                        start: project.start.to_string(),
                        end: project.end.to_string(),
                        confirm_delete: false,
                    });
                }
            }
            _ if action.starts_with("field:") => {
                if let Some((field, text)) = action[6..].split_once(':')
                    && let Ok(text) = serde_json::from_str::<String>(text)
                    && let Some(draft) = &mut self.draft
                {
                    match field {
                        "name" => draft.name = text,
                        "start" => draft.start = text,
                        "end" => draft.end = text,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn save(&mut self) {
        let Some(draft) = &self.draft else { return };
        let name = draft.name.trim().to_owned();
        let start = NaiveDate::parse_from_str(&draft.start, "%Y-%m-%d");
        let end = NaiveDate::parse_from_str(&draft.end, "%Y-%m-%d");
        if name.is_empty() {
            self.error = Some(self.text("请填写项目名称", "Enter a project name").into());
            return;
        }
        let (Ok(start), Ok(end)) = (start, end) else {
            self.error = Some(
                self.text("日期格式：2026-12-05", "Date format: 2026-12-05")
                    .into(),
            );
            return;
        };
        if start > end {
            self.error = Some(
                self.text(
                    "结束日期不能早于开始日期",
                    "End date must follow start date",
                )
                .into(),
            );
            return;
        }
        let before = self.projects.items.clone();
        if let Some(id) = draft.id {
            if let Some(project) = self.projects.items.iter_mut().find(|p| p.id == id) {
                project.name = name;
                project.start = start;
                project.end = end;
            }
        } else {
            self.projects.items.push(Project {
                id: self.projects.next_id(),
                name,
                start,
                end,
            });
        }
        if let Err(error) = self.projects.save(&self.data_dir.join("projects.json")) {
            self.projects.items = before;
            self.error = Some(format!(
                "{}: {error}",
                self.text("保存失败", "Could not save")
            ));
        } else {
            self.year = start.year();
            self.draft = None;
        }
    }

    fn delete(&mut self) {
        let Some(id) = self.draft.as_ref().and_then(|d| d.id) else {
            return;
        };
        let before = self.projects.items.clone();
        self.projects.items.retain(|p| p.id != id);
        if let Err(error) = self.projects.save(&self.data_dir.join("projects.json")) {
            self.projects.items = before;
            self.error = Some(format!(
                "{}: {error}",
                self.text("保存失败", "Could not save")
            ));
        } else {
            self.draft = None;
        }
    }

    fn show(&self) -> Result<(), String> {
        let mut screen = String::from("~~~\n");
        if let Some(draft) = &self.draft {
            let title = if draft.id.is_some() {
                self.text("编辑项目", "Edit project")
            } else {
                self.text("新项目", "New project")
            };
            let back = self.text("返回", "Back");
            let save = self.text("保存", "Save");
            let label_width = if self.chinese { 38 } else { 52 };
            screen.push_str(&format!("::  | action=cancel tooltip=\"{back}\" gap=8 :: {title} | bold=true fill=true :: {save} | action=save\n"));
            for (label, key, value, placeholder) in [
                (
                    self.text("项目", "Project"),
                    "name",
                    &draft.name,
                    self.text("填写项目名称", "Project name"),
                ),
                (
                    self.text("开始", "Start"),
                    "start",
                    &draft.start,
                    "YYYY-MM-DD",
                ),
                (self.text("结束", "End"), "end", &draft.end, "YYYY-MM-DD"),
            ] {
                let shown = if value.is_empty() { placeholder } else { value };
                screen.push_str(&format!(
                    ":: {label} | width={label_width} color=gray gap=6 :: {} | action=field:{key} input={} fill=true\n",
                    clean(shown), encode_input(value),
                ));
            }
            if draft.id.is_some() {
                if draft.confirm_delete {
                    let prompt = self.text("删除此项目？", "Delete project?");
                    let cancel = self.text("取消", "Cancel");
                    let delete = self.text("删除", "Delete");
                    screen.push_str(&format!(":: {prompt} | color=gray fill=true :: {cancel} | action=keep :: {delete} | action=delete-confirmed\n"));
                } else {
                    screen.push_str(&format!(
                        "{} | action=delete color=gray\n",
                        self.text("删除项目", "Delete project")
                    ));
                }
            }
            if let Some(error) = &self.error {
                screen.push_str(&format!("{} | color=gray\n", clean(error)));
            }
        } else {
            self.show_projects(&mut screen)?;
        }
        let mut output = io::stdout().lock();
        output
            .write_all(screen.as_bytes())
            .and_then(|_| output.flush())
            .map_err(|e| e.to_string())
    }

    fn show_projects(&self, screen: &mut String) -> Result<(), String> {
        let year = self.year;
        let previous = self.text("上一年", "Previous year");
        let next = self.text("下一年", "Next year");
        let add = self.text("添加项目", "Add project");
        screen.push_str(&format!(
            "::  | action=previous tooltip=\"{previous}\" gap=8 :: {year} | bold=true fill=true ::  | action=next tooltip=\"{next}\" gap=8 ::  | action=add tooltip=\"{add}\"\n"
        ));
        let mut visible: Vec<_> = self
            .projects
            .items
            .iter()
            .filter(|p| p.start.year() <= year && p.end.year() >= year)
            .collect();
        visible.sort_by_key(|p| (p.start, p.id));
        if visible.is_empty() {
            screen.push_str(&format!(
                "{} | color=gray\n",
                self.text("暂无项目", "No projects")
            ));
            return Ok(());
        }
        let date_width = if visible
            .iter()
            .any(|p| p.start.year() != year || p.end.year() != year)
        {
            125
        } else {
            98
        };
        let compact = self.width < 250;
        if !compact {
            let july = self.text("7月", "Jul");
            screen.push_str(&format!(":: | width=70 gap=4 :: {july} | fill=true align=center color=gray gap=4 :: | width={date_width}\n"));
        }
        screen.push_str("| pane=projects hidden=true\n");
        let cache = self.data_dir.join("cache");
        if !compact {
            fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        }
        for project in visible {
            let image_path = cache.join(format!(
                "{}-{year}-{}-{}-{}.png",
                project.id,
                project.start,
                project.end,
                if self.dark { "dark" } else { "light" }
            ));
            if !compact && !image_path.exists() {
                timeline::render(project.start, project.end, year, 240, 10, self.dark)
                    .save(&image_path)
                    .map_err(|e| e.to_string())?;
            }
            let dates = if project.start.year() == year && project.end.year() == year {
                format!(
                    "{}–{}",
                    project.start.format("%m.%d"),
                    project.end.format("%m.%d")
                )
            } else {
                format!(
                    "{}–{}",
                    project.start.format("%y.%m.%d"),
                    project.end.format("%y.%m.%d")
                )
            };
            let tooltip = clean(&format!(
                "{}  {} – {}",
                project.name, project.start, project.end
            ))
            .replace('"', "”")
            .replace('\'', "’");
            if self.width < 195 {
                screen.push_str(&format!(
                    "{} | action=edit:{} tooltip=\"{tooltip}\"\n{} | action=edit:{} color=gray tooltip=\"{tooltip}\"\n",
                    clean(&project.name), project.id, dates, project.id,
                ));
                continue;
            }
            if compact {
                screen.push_str(&format!(
                    ":: {} | fill=true action=edit:{} tooltip=\"{tooltip}\" gap=4 :: {} | width={date_width} align=right color=gray action=edit:{} tooltip=\"{tooltip}\"\n",
                    clean(&project.name), project.id, dates, project.id,
                ));
                continue;
            }
            screen.push_str(&format!(
                ":: {} | width=70 action=edit:{} tooltip=\"{tooltip}\" gap=4 :: | image=\"{}\" height=10 fill=true align=center action=edit:{} gap=4 :: {} | width={date_width} align=right color=gray action=edit:{} tooltip=\"{tooltip}\"\n",
                clean(&project.name), project.id, image_path.display(), project.id, dates, project.id,
            ));
        }
        Ok(())
    }
}

fn clean(text: &str) -> String {
    text.replace("::", "：")
        .replace('|', "¦")
        .replace(['\r', '\n'], " ")
}

fn encode_input(text: &str) -> String {
    text.as_bytes()
        .iter()
        .map(|byte| format!("%{byte:02X}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_names_in_inline_input_without_creating_actions() {
        assert_eq!(
            clean("A :: B | action=delete\nC"),
            "A ： B ¦ action=delete C"
        );
        assert_eq!(encode_input("项目 |"), "%E9%A1%B9%E7%9B%AE%20%7C");
    }

    #[test]
    fn changing_width_keeps_project_dates_visible_and_restores_the_timeline() {
        let dir =
            std::env::temp_dir().join(format!("pecofence-timeline-size-{}", std::process::id()));
        let mut app = App {
            projects: Projects {
                items: vec![Project {
                    id: 1,
                    name: "测试项目".into(),
                    start: NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
                    end: NaiveDate::from_ymd_opt(2026, 9, 3).unwrap(),
                }],
            },
            draft: None,
            year: 2026,
            error: None,
            data_dir: dir.clone(),
            dark: true,
            width: 180,
            chinese: true,
        };
        let mut small = String::new();
        app.show_projects(&mut small).unwrap();
        assert!(small.contains("测试项目") && small.contains("01.02–09.03"));
        assert!(!small.contains("image="));
        app.act(r#"{"type":"size","width":300}"#);
        let mut large = String::new();
        app.show_projects(&mut large).unwrap();
        assert!(large.contains("image=") && large.contains("01.02–09.03"));
        fs::remove_file(
            dir.join("cache")
                .join("1-2026-2026-01-02-2026-09-03-dark.png"),
        )
        .unwrap();
        fs::remove_dir(dir.join("cache")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn inline_edit_saves_and_rejects_reversed_dates() {
        let dir =
            std::env::temp_dir().join(format!("pecofence-timeline-flow-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut app = App {
            projects: Projects::default(),
            draft: None,
            year: 2026,
            error: None,
            data_dir: dir.clone(),
            dark: true,
            width: 280,
            chinese: true,
        };
        app.act("add");
        app.act("field:name:\"项目 | A\"");
        app.act("field:start:\"2026-07-01\"");
        app.act("field:end:\"2026-06-01\"");
        app.act("save");
        assert!(app.error.is_some());
        assert!(!dir.join("projects.json").exists());
        app.act("field:end:\"2026-08-01\"");
        app.act("save");
        let saved = Projects::load(&dir.join("projects.json")).unwrap();
        assert_eq!(saved.items[0].name, "项目 | A");
        app.act("edit:1");
        app.act("field:name:\"新名称\"");
        app.act("save");
        assert_eq!(
            Projects::load(&dir.join("projects.json")).unwrap().items[0].name,
            "新名称"
        );
        fs::remove_file(dir.join("projects.json")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
