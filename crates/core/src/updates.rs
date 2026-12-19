//! In-app updates for the installer and ZIP editions (the Store updates the app itself):
//! whether GitHub's latest release is newer and which file the installer downloads. The
//! network and the hand-off to setup live in the app. The project's website holds a copy of
//! the latest release (`update.json`) for networks that cannot reach GitHub's API.

use serde::Deserialize;

pub const REPOSITORY: &str = "DayuanJiang/PecoFence";

/// GitHub's newest published release; drafts and prereleases are never "latest".
pub fn latest_release_url() -> String {
    format!("https://api.github.com/repos/{REPOSITORY}/releases/latest")
}

/// Where the release files of this repository are downloaded from.
pub fn download_base() -> String {
    format!("https://github.com/{REPOSITORY}/releases/download/")
}

/// The project's website: the check's second source and its own download page.
pub const SITE: &str = "https://pecofence.jiang.jp/";

/// The site's copy of the latest published release (`scripts/build-site.py` writes it), asked
/// when GitHub's API gives no answer.
pub fn site_update_url() -> String {
    format!("{SITE}update.json")
}

/// The site's download section in the UI language `ui_language`; English is at the site root.
pub fn site_download_page(ui_language: &str) -> String {
    match ui_language {
        "zh-CN" | "zh-TW" | "ja" | "ko" | "de" | "fr" | "es" | "it" | "pt-BR" | "ru" => {
            format!("{SITE}{ui_language}/#download")
        }
        _ => format!("{SITE}#download"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    /// The release page, opened by the ZIP edition (the site's download section for a release
    /// read from the site).
    pub page: String,
    /// The release notes' first sentence (the card's line when it is in the UI's language);
    /// empty when they have none.
    pub summary: String,
    /// The first point of the release's Store notes in the UI's language (the card's line),
    /// filled in by the app once a newer version is found.
    pub store_line: Option<String>,
    /// The setup EXE, when the release has one.
    pub setup: Option<SetupAsset>,
    /// The portable zip, which the ZIP edition replaces its own files with (`zip_update`).
    pub zip: Option<ZipAsset>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZipAsset {
    pub url: String,
    /// The size the release lists: a download of another size is not unpacked.
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetupAsset {
    pub name: String,
    pub url: String,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// The first sentence of release notes in Markdown: the first line with words that is no
/// heading (list marks, links, code marks and bold taken off), up to its first full stop.
pub fn first_sentence(notes: &str) -> String {
    let line = notes
        .lines()
        .map(str::trim)
        // Headings are titles, not sentences.
        .filter(|l| !l.starts_with('#'))
        .map(|l| plain_text(l.trim_start_matches(['-', '*', '>', ' '])))
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();
    let end = line
        .char_indices()
        .find(|(_, c)| matches!(c, '。' | '！' | '？'))
        .map(|(i, c)| i + c.len_utf8())
        .or_else(|| line.find(". ").map(|i| i + 1))
        .unwrap_or(line.len());
    line[..end].trim().to_string()
}

/// A line of Markdown as plain text: a link `[text](url)` (or image) keeps its text, code
/// marks and bold go.
fn plain_text(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let link = rest[open..].find(']').map(|i| open + i).and_then(|close| {
            let url = rest[close + 1..].strip_prefix('(')?;
            let end = url.find(')')?;
            Some((close, rest.len() - url.len() + end + 1))
        });
        match link {
            Some((close, after)) => {
                let before = &rest[..open];
                out.push_str(before.strip_suffix('!').unwrap_or(before));
                out.push_str(&rest[open + 1..close]);
                rest = &rest[after..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// The update card's line from the notes' first sentence: only when it is in the UI's language
/// (Simplified Chinese text for the zh-CN UI, other text for English; the notes are written in
/// one of them), cut after about `max_chars` characters at a word with "…". None: the card
/// says something general instead.
pub fn card_line(summary: &str, ui_language: &str, max_chars: usize) -> Option<String> {
    let han = summary
        .chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    // The notes are Simplified Chinese: a zh-TW UI gets its line from its own Store notes.
    let fits = if han {
        ui_language == "zh-CN"
    } else {
        ui_language == "en"
    };
    if summary.trim().is_empty() || !fits {
        return None;
    }
    Some(shorten(summary, max_chars))
}

/// `text` cut after about `max_chars` characters with "…" (at a word in text with spaces).
pub fn shorten(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    let cut = match cut.rfind(' ') {
        Some(i) if i > max_chars / 2 => &cut[..i],
        _ => &cut[..],
    };
    format!(
        "{}…",
        cut.trim_end_matches([',', ';', ' ', '，', '；', '、'])
    )
}

/// Where the raw files of a tag are (`<base><repository>/<tag>/<path>`).
pub const RAW_BASE: &str = "https://raw.githubusercontent.com/";

/// The Store notes of release `version` for the UI language `ui_language` (the files of
/// `docs/store/v2-i18n`; English is `en-US`); None for a language without a file.
pub fn store_notes_url(raw_base: &str, version: &str, ui_language: &str) -> Option<String> {
    let file = match ui_language {
        "en" => "en-US",
        "zh-CN" | "zh-TW" | "ja" | "ko" | "de" | "fr" | "es" | "it" | "pt-BR" | "ru" | "tr" => {
            ui_language
        }
        _ => return None,
    };
    Some(format!(
        "{raw_base}{REPOSITORY}/v{version}/docs/store/v2-i18n/{file}.json"
    ))
}

/// The first point of a Store notes file's `releaseNotes`: the first line after its heading
/// (「本次更新：」, "What's new:"), without the bullet mark.
pub fn store_notes_line(json: &str) -> Option<String> {
    let file: serde_json::Value = serde_json::from_str(json).ok()?;
    file.get("releaseNotes")?
        .as_str()?
        .lines()
        .skip(1)
        .map(|l| {
            l.trim()
                .trim_start_matches(['·', '•', '・', '-', '*'])
                .trim()
        })
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

pub fn setup_name(version: &str) -> String {
    format!("pecofence-v{version}-x64-setup.exe")
}

pub fn zip_name(version: &str) -> String {
    format!("pecofence-v{version}-x64-portable.zip")
}

/// Parses `releases/latest`. Files only count at their exact place under `download_base`
/// (`<base><tag>/<name>`), so an unexpected response cannot point setup somewhere else; the
/// release page is built from the tag rather than taken from the response.
pub fn parse_release(json: &str, download_base: &str) -> Result<Release, String> {
    let api: ApiRelease = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let version = api.tag_name.strip_prefix('v').unwrap_or(&api.tag_name);
    if parse_version(version).is_none() {
        return Err(format!("unexpected release tag {}", api.tag_name));
    }
    let name = setup_name(version);
    let asset = |wanted: &str| {
        let url = format!("{download_base}{}/{wanted}", api.tag_name);
        api.assets
            .iter()
            .find(|a| a.name == wanted && a.browser_download_url == url)
            .map(|a| (url, a.size))
    };
    let setup = asset(&name).map(|(url, _)| SetupAsset { name, url });
    let zip = asset(&zip_name(version))
        .filter(|(_, size)| *size > 0)
        .map(|(url, size)| ZipAsset { url, size });
    Ok(Release {
        version: version.to_string(),
        summary: first_sentence(api.body.as_deref().unwrap_or("")),
        store_line: None,
        page: format!(
            "https://github.com/{REPOSITORY}/releases/tag/{}",
            api.tag_name
        ),
        setup,
        zip,
    })
}

/// The GitHub page of the release of `version` ("0.5.7"), where its notes are.
pub fn release_page(version: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/tag/v{version}")
}

/// The site's `update.json`: the latest published release's version, whether it has a setup,
/// the size of its portable zip, and the first point of its Store notes per UI language.
#[derive(Deserialize)]
struct SiteUpdate {
    version: String,
    #[serde(default)]
    setup: bool,
    #[serde(default)]
    zip: u64,
    #[serde(default)]
    notes: std::collections::HashMap<String, String>,
}

/// Parses the site's `update.json` for the UI language `ui_language`. The file names no
/// address: setup is the release's file at its exact place under `download_base` and the page
/// is the site's own download section, so an unexpected file cannot point setup or the browser
/// somewhere else.
pub fn parse_site_update(
    json: &str,
    download_base: &str,
    ui_language: &str,
) -> Result<Release, String> {
    let file: SiteUpdate = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if parse_version(&file.version).is_none() {
        return Err(format!("unexpected version {}", file.version));
    }
    let name = setup_name(&file.version);
    let setup = file.setup.then(|| SetupAsset {
        url: format!("{download_base}v{}/{name}", file.version),
        name,
    });
    let zip = (file.zip > 0).then(|| ZipAsset {
        url: format!(
            "{download_base}v{}/{}",
            file.version,
            zip_name(&file.version)
        ),
        size: file.zip,
    });
    let store_line = file
        .notes
        .get(ui_language)
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty());
    Ok(Release {
        version: file.version,
        page: site_download_page(ui_language),
        summary: String::new(),
        store_line,
        setup,
        zip,
    })
}

/// `major.minor.patch`, with an optional `-prerelease` (letters, digits, `.`, `-`) that sorts
/// before the release.
pub fn parse_version(version: &str) -> Option<([u64; 3], bool)> {
    let (numbers, prerelease) = match version.split_once('-') {
        Some((numbers, suffix)) => {
            let allowed = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'-';
            if suffix.is_empty() || !suffix.bytes().all(allowed) {
                return None;
            }
            (numbers, true)
        }
        None => (version, false),
    };
    let mut parts = numbers.split('.').map(|p| p.parse::<u64>().ok());
    let parsed = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some((parsed, prerelease))
}

/// Whether `candidate` should be offered to a copy running `current`. A prerelease is only
/// offered to prerelease copies: a tag like `v0.2.0-beta.1` can still be GitHub's "latest".
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some((_, true)), Some((_, false))) => false,
        (Some((new, new_pre)), Some((old, old_pre))) => {
            new > old || (new == old && old_pre && !new_pre)
        }
        _ => false,
    }
}

/// The HTTP status in an error text of the platform's `http::get` (`HTTP 403 from <address>`),
/// as a number for the log: the shareable log keeps no text of an error but its Windows codes,
/// and a company's proxy that refuses a download answers with a status, not with such a code.
pub fn http_status(error: &str) -> Option<u32> {
    let (status, _) = error.strip_prefix("HTTP ")?.split_once(' ')?;
    status.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_http_status_of_a_refused_download_is_read_from_the_error_text() {
        let refused = format!("HTTP 403 from {BASE}v0.5.4/pecofence-v0.5.4-x64-portable.zip");
        assert_eq!(http_status(&refused), Some(403));
        assert_eq!(http_status("HTTP 407 from https://example.com/"), Some(407));
        // WinHTTP's own failures carry a Windows code and no status.
        assert_eq!(http_status("WinHttpSendRequest: (0x80072EFE)"), None);
        assert_eq!(http_status("HTTP from nowhere"), None);
        assert_eq!(http_status(""), None);
    }

    const BASE: &str = "https://github.com/DayuanJiang/PecoFence/releases/download/";

    fn release_json(tag: &str, assets: &[(&str, &str)]) -> String {
        let assets: Vec<_> = assets
            .iter()
            .map(|(name, url)| serde_json::json!({ "name": name, "browser_download_url": url, "size": 5_000_000 }))
            .collect();
        serde_json::json!({
            "tag_name": tag,
            "html_url": "file:///C:/Windows/System32/calc.exe",
            "assets": assets,
        })
        .to_string()
    }

    #[test]
    fn a_versions_notes_are_on_its_release_page() {
        let page = "https://github.com/DayuanJiang/PecoFence/releases/tag/v0.5.7";
        assert_eq!(release_page("0.5.7"), page);
    }

    #[test]
    fn versions_compare_numerically_and_prereleases_come_first() {
        assert!(is_newer("0.1.4", "0.1.3"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("0.2.0", "0.2.0-beta.1"));
        // Prerelease copies get newer prereleases; suffixes of one version are not ordered.
        assert!(is_newer("0.3.0-beta.1", "0.2.0-beta.1"));
        assert!(!is_newer("0.2.0-beta.2", "0.2.0-beta.1"));
        assert!(!is_newer("0.1.3", "0.1.3"));
        assert!(!is_newer("0.1.2", "0.1.3"));
        assert!(!is_newer("0.2.0-beta.1", "0.2.0"));
        // Release copies are never offered a prerelease, even a higher one.
        assert!(!is_newer("0.3.0-beta.1", "0.2.0"));
        assert!(!is_newer("0.2.0-../../x", "0.1.0-a"));
        assert!(!is_newer("0.2.0-", "0.1.0-a"));
        assert!(!is_newer("0.1", "0.0.1"));
        assert!(!is_newer("0.1.4.1", "0.1.3"));
        assert!(!is_newer("latest", "0.1.3"));
    }

    #[test]
    fn picks_the_setup_from_this_repository() {
        let exe = format!("{BASE}v0.1.4/pecofence-v0.1.4-x64-setup.exe");
        let json = release_json(
            "v0.1.4",
            &[
                (
                    "pecofence-v0.1.4-x64-portable.zip",
                    "https://example.invalid/zip",
                ),
                ("pecofence-v0.1.4-x64-setup.exe", &exe),
            ],
        );
        let release = parse_release(&json, BASE).unwrap();
        assert_eq!(release.version, "0.1.4");
        // Not the response's html_url: that is never opened.
        assert_eq!(
            release.page,
            "https://github.com/DayuanJiang/PecoFence/releases/tag/v0.1.4"
        );
        assert_eq!(
            release.setup,
            Some(SetupAsset {
                name: "pecofence-v0.1.4-x64-setup.exe".into(),
                url: exe,
            })
        );
        // The zip listed there is somewhere else: not offered.
        assert_eq!(release.zip, None);
    }

    /// The ZIP edition's file: the release's portable zip at its place, with the listed size.
    #[test]
    fn picks_the_portable_zip_with_its_size() {
        let zip = format!("{BASE}v0.5.2/pecofence-v0.5.2-x64-portable.zip");
        let json = release_json("v0.5.2", &[("pecofence-v0.5.2-x64-portable.zip", &zip)]);
        let release = parse_release(&json, BASE).unwrap();
        assert_eq!(
            release.zip,
            Some(ZipAsset {
                url: zip.clone(),
                size: 5_000_000
            })
        );
        assert_eq!(release.setup, None);
        // An answer without a size gives no zip to check the download against.
        let sizeless = json.replace(r#""size":5000000"#, r#""size":0"#);
        assert_eq!(parse_release(&sizeless, BASE).unwrap().zip, None);
        // The site's copy names the size alone; the address is built here.
        let site = parse_site_update(r#"{"version":"0.5.2","zip":4321}"#, BASE, "en").unwrap();
        assert_eq!(
            site.zip,
            Some(ZipAsset {
                url: zip,
                size: 4321
            })
        );
    }

    #[test]
    fn a_setup_from_elsewhere_is_not_offered() {
        assert_eq!(
            parse_release(&release_json("v0.1.4", &[]), BASE)
                .unwrap()
                .setup,
            None
        );
        let elsewhere = release_json(
            "v0.1.4",
            &[(
                "pecofence-v0.1.4-x64-setup.exe",
                "https://example.invalid/setup.exe",
            )],
        );
        assert_eq!(parse_release(&elsewhere, BASE).unwrap().setup, None);
        let escaping = format!("{BASE}../../../other/repo/releases/download/v0.1.4/");
        let climbing = release_json(
            "v0.1.4",
            &[(
                "pecofence-v0.1.4-x64-setup.exe",
                &format!("{escaping}pecofence-v0.1.4-x64-setup.exe"),
            )],
        );
        assert_eq!(parse_release(&climbing, BASE).unwrap().setup, None);
        assert!(parse_release(&release_json("nightly", &[]), BASE).is_err());
        assert!(parse_release("not json", BASE).is_err());
    }

    /// The site's file gives the same release as GitHub's API: the setup at its place on
    /// GitHub, the site's download section as the page, the card's line in the UI language.
    #[test]
    fn the_site_file_gives_the_release() {
        let json = r#"{"version":"0.3.4","setup":true,"page":"https://example.invalid/",
            "notes":{"en":"Typing no longer stutters.","zh-CN":"输入中文不再卡顿。","de":"  "}}"#;
        let release = parse_site_update(json, BASE, "zh-CN").unwrap();
        assert_eq!(release.version, "0.3.4");
        assert_eq!(
            release.setup,
            Some(SetupAsset {
                name: "pecofence-v0.3.4-x64-setup.exe".into(),
                url: format!("{BASE}v0.3.4/pecofence-v0.3.4-x64-setup.exe"),
            })
        );
        // Not the file's page: the site's own download section in the UI language.
        assert_eq!(release.page, "https://pecofence.jiang.jp/zh-CN/#download");
        assert_eq!(release.store_line.as_deref(), Some("输入中文不再卡顿。"));
        let english = parse_site_update(json, BASE, "en").unwrap();
        assert_eq!(english.page, "https://pecofence.jiang.jp/#download");
        assert_eq!(
            english.store_line.as_deref(),
            Some("Typing no longer stutters.")
        );
        // No line for the language (or an empty one): the card says something general.
        assert_eq!(
            parse_site_update(json, BASE, "ja").unwrap().store_line,
            None
        );
        assert_eq!(
            parse_site_update(json, BASE, "de").unwrap().store_line,
            None
        );
        // A release without a setup, and versions that are none.
        let zip_only = parse_site_update(r#"{"version":"0.3.4"}"#, BASE, "en").unwrap();
        assert_eq!(zip_only.setup, None);
        // A site file from before the zip's size was written: the release page, as before.
        assert_eq!(zip_only.zip, None);
        assert!(parse_site_update(r#"{"version":"0.3.4/../x","setup":true}"#, BASE, "en").is_err());
        assert!(parse_site_update(r#"{"version":"latest"}"#, BASE, "en").is_err());
        assert!(parse_site_update("<html>captive portal</html>", BASE, "en").is_err());
        assert_eq!(site_update_url(), "https://pecofence.jiang.jp/update.json");
    }

    /// The card's line: the notes' first sentence in the UI's language, cut when long.
    #[test]
    fn the_card_takes_the_notes_first_sentence_in_the_ui_language() {
        assert_eq!(
            first_sentence("## 0.3.3\n\n这一版修好了速览卡顿。还有别的。"),
            "这一版修好了速览卡顿。"
        );
        assert_eq!(
            first_sentence("PecoFence 0.3.3 fixes the Peek. It also checks for updates."),
            "PecoFence 0.3.3 fixes the Peek."
        );
        assert_eq!(first_sentence(""), "");
        // Links keep their text; code marks and bold go.
        assert_eq!(
            first_sentence(
                "- See [the manual](https://x.io/m.html) for `pecofence-cli`, **Peek** and ![](i.png)[x] marks. More."
            ),
            "See the manual for pecofence-cli, Peek and [x] marks."
        );
        assert_eq!(
            first_sentence("* 新增 [智能栅栏](https://x.io/a)，用 `Ctrl+F` 筛选。还有。"),
            "新增 智能栅栏，用 Ctrl+F 筛选。"
        );
        assert_eq!(
            card_line("修好了卡顿。", "zh-CN", 110).as_deref(),
            Some("修好了卡顿。")
        );
        // The notes are Simplified Chinese: not for a Traditional Chinese UI.
        assert_eq!(card_line("修好了卡顿。", "zh-TW", 110), None);
        assert_eq!(card_line("修好了卡顿。", "en", 110), None);
        assert_eq!(card_line("Fixes the Peek.", "zh-CN", 110), None);
        assert_eq!(
            card_line("Fixes the Peek.", "en", 110).as_deref(),
            Some("Fixes the Peek.")
        );
        assert_eq!(card_line("Fixes the Peek.", "de", 110), None);
        let long = "PecoFence 0.3.2 lets the icons outside your fences stay wherever you put them on the desktop, adds smart fences";
        let cut = card_line(long, "en", 60).unwrap();
        assert!(
            cut.ends_with('…') && cut.chars().count() <= 61 && !cut.contains("  "),
            "{cut}"
        );
        assert!(long.starts_with(cut.trim_end_matches('…')), "{cut}");
    }

    /// The card's line from the Store notes: the first point after the heading, for the UI
    /// language's file (English is en-US). The text is 0.3.2's zh-CN.json.
    #[test]
    fn the_card_takes_the_store_notes_first_point() {
        let zh = r#"{"releaseNotes": "本次更新：\n· 「自由摆放」：不在栅栏里的图标，拖到桌面哪里就留在哪里，和 Windows 桌面一样。在其中一个图标上点右键，选「自由摆放」就能打开。\n· 新增智能栅栏：显示一个搜索的最新结果，比如「最近 7 天下载」。在托盘菜单选「新建智能栅栏…」就能新建。\n· 在文件夹栅栏或智能栅栏里按 Ctrl+F，边打字边筛选。\n· 每个虚拟桌面可以有自己的栅栏：右键点栅栏，在「在哪个虚拟桌面显示」里选。\n· 速览搜索多了类型标签，比如「文档」「图片」。每个结果都能右键打开菜单。\n· 把文件拖到栅栏里的程序上，就用这个程序打开。\n· 「适应内容大小」让栅栏的高度正好放下图标。Ctrl+Z 能撤销移动或删除栅栏。\n· 资源管理器忙的时候，栅栏不再卡住。在较慢的电脑上，滚动更流畅。\n修复：\n· 刚登录或刚切换虚拟桌面时，双击桌面又能隐藏栅栏了。\n· 指向文件夹的快捷方式按「快捷方式」规则整理，不再混进程序里。\n· 改了显示缩放以后，栅栏不再叠在一起。\n· 启动时如果杀毒软件正占用配置文件，布局不会再被换成默认的栅栏。"}"#;
        assert_eq!(
            store_notes_line(zh).as_deref(),
            Some(
                "「自由摆放」：不在栅栏里的图标，拖到桌面哪里就留在哪里，和 Windows 桌面一样。在其中一个图标上点右键，选「自由摆放」就能打开。"
            )
        );
        assert_eq!(
            shorten(
                "「自由摆放」：不在栅栏里的图标，拖到桌面哪里就留在哪里，和 Windows 桌面一样。在其中一个图标上点右键，选「自由摆放」就能打开。",
                110
            ),
            "「自由摆放」：不在栅栏里的图标，拖到桌面哪里就留在哪里，和 Windows 桌面一样。在其中一个图标上点右键，选「自由摆放」就能打开。"
        );
        let en = r#"{"releaseNotes":"What's new:\n· Typing Chinese in the Peek search no longer stutters.\n· More."}"#;
        assert_eq!(
            store_notes_line(en).as_deref(),
            Some("Typing Chinese in the Peek search no longer stutters.")
        );
        assert_eq!(store_notes_line(r#"{"releaseNotes":"Heading only"}"#), None);
        assert_eq!(store_notes_line("not json"), None);
        assert_eq!(
            store_notes_url(RAW_BASE, "0.3.3", "en").as_deref(),
            Some(
                "https://raw.githubusercontent.com/DayuanJiang/PecoFence/v0.3.3/docs/store/v2-i18n/en-US.json"
            )
        );
        assert_eq!(
            store_notes_url("http://127.0.0.1:8721/", "0.3.3", "zh-CN").as_deref(),
            Some(
                "http://127.0.0.1:8721/DayuanJiang/PecoFence/v0.3.3/docs/store/v2-i18n/zh-CN.json"
            )
        );
        assert_eq!(store_notes_url(RAW_BASE, "0.3.3", "system"), None);
        assert_eq!(
            store_notes_url(RAW_BASE, "0.5.6", "tr").as_deref(),
            Some(
                "https://raw.githubusercontent.com/DayuanJiang/PecoFence/v0.5.6/docs/store/v2-i18n/tr.json"
            )
        );
    }

    /// Every display language has Store notes the update card can read: a language added to
    /// `i18n::SUPPORTED` without its place in `store_notes_url`, or without its file in
    /// `docs/store/v2-i18n`, showed the card's general sentence (Turkish, before 0.5.6 went out).
    #[test]
    fn every_display_language_has_store_notes_with_a_first_line() {
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/store/v2-i18n");
        for &language in crate::i18n::SUPPORTED {
            let tag = language.tag();
            let url = store_notes_url(RAW_BASE, "0.5.6", tag)
                .unwrap_or_else(|| panic!("no Store notes address for {tag}"));
            let name = url.rsplit('/').next().unwrap();
            // The files are read where the sources are (the dev box, CI); the test boxes get
            // the test programs alone, and there the addresses above are the whole check.
            if !folder.is_dir() {
                continue;
            }
            let json = std::fs::read_to_string(folder.join(name))
                .unwrap_or_else(|e| panic!("docs/store/v2-i18n/{name}: {e}"));
            assert!(
                store_notes_line(&json).is_some(),
                "docs/store/v2-i18n/{name} has no first line under its heading"
            );
        }
    }
}
