use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Projects {
    pub items: Vec<Project>,
}

impl Projects {
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| format!("项目数据无法读取：{e}。原文件没有被修改。")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("项目数据无法打开：{e}")),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let parent = path.parent().ok_or("项目数据路径无效")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let temporary = path.with_extension("json.tmp");
        let mut file = fs::File::create(&temporary).map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&temporary, path).map_err(|e| e.to_string())
    }

    pub fn next_id(&self) -> u64 {
        self.items.iter().map(|p| p.id).max().unwrap_or(0) + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reloads_real_projects() {
        let dir =
            std::env::temp_dir().join(format!("pecofence-timeline-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("projects.json");
        let mut data = Projects::default();
        data.items.push(Project {
            id: data.next_id(),
            name: "一个项目".into(),
            start: NaiveDate::from_ymd_opt(2026, 12, 5).unwrap(),
            end: NaiveDate::from_ymd_opt(2027, 2, 6).unwrap(),
        });
        data.save(&path).unwrap();
        data.items[0].name = "修改后".into();
        data.save(&path).unwrap();
        let loaded = Projects::load(&path).unwrap();
        assert_eq!(loaded.items[0].name, "修改后");
        assert_eq!(loaded.items[0].end, data.items[0].end);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
