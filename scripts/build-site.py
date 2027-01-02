"""Build the static product site into dist/site.

Renders site/template.html and site/404.html once per language in site/i18n/, and beside it that
language's animated manual (site/manual, scripts/manual_i18n.py) with the same header
and footer (site/partials). Copies site/assets and the localized README hero images,
and writes CNAME, robots.txt and sitemap.xml for GitHub Pages, and update.json, the app's
second source for its update check, from the latest published release on GitHub, and plugins/,
the app's third address of the plugin store, from the plugin repository (the two steps that need
the network). No dependencies beyond the standard library; the plugin store's copy is fetched
with git.
"""
import argparse
import datetime
import hashlib
import html
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import manual_i18n  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
SITE = ROOT / "site"
FEATURES = ["groups", "search", "dialog", "peek", "tabs", "rules", "portal", "hide", "smart", "vdesk", "place", "undo"]
DETAILS = ["glass", "files", "space", "back", "footprint", "safe"]
FEATURE_ICONS = ["grid", "search", "jump", "cursor", "layers", "spark", "folder", "expand", "smart", "desktops", "place",
                 "undo"]
DETAIL_ICONS = ["spark", "cursor", "expand", "restore", "feather", "shield"]
# The other switches of Settings > Tools (小工具), listed below the feature gallery; dialog jump
# (feature "dialog") has a card of its own.
TOOLS = ["note", "clock", "plugin"]
TOOL_ICONS = ["note", "clock", "code"]
# The manual lesson each feature's animation and step-by-step link come from.
FEATURE_LESSONS = {"search": "search", "dialog": "dialog-jump", "groups": "create", "peek": "peek", "tabs": "tabs",
                   "rules": "rules", "portal": "portal", "hide": "hide", "smart": "smart", "vdesk": "vdesk",
                   "place": "free-place", "undo": "undo"}
STORE = "https://apps.microsoft.com/detail/9MV6WG3XNWSX"
# The plugin repository, whose branch "index" holds the signed plugin list and the plugins' files
# (REPO in crates/core/src/plugins.rs).
PLUGINS = "https://github.com/DayuanJiang/PecoFence-plugins"
# Cloudflare Pages' headers for the plugin store's copy: the app checks every file's SHA-256, so
# nothing on the way may rewrite one (Cloudflare changes HTML pages it serves, for example the
# mail addresses in them), and a plugin's page never opens as a page of this site.
HEADERS = """/plugins/*
  Content-Type: application/octet-stream
  Cache-Control: public, max-age=0, must-revalidate, no-transform
"""
PLACEHOLDER = re.compile(r"\{\{(t|raw):([\w.]+)\}\}|\{\{(\w+)\}\}")
OG_LOCALES = {
    "en": "en_US", "zh-CN": "zh_CN", "zh-TW": "zh_TW", "ja": "ja_JP", "ko": "ko_KR",
    "de": "de_DE", "fr": "fr_FR", "es": "es_ES", "pt-BR": "pt_BR", "ru": "ru_RU",
    "it": "it_IT",
}


def fetch(url):
    """A text file from GitHub; the API gets GITHUB_TOKEN when it is set (Actions: no rate limit)."""
    headers = {"User-Agent": "pecofence-site-build"}
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token and url.startswith("https://api.github.com/"):
        headers["Authorization"] = f"Bearer {token}"
    with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=30) as response:
        return response.read().decode("utf-8")


def store_files(target):
    """The files of the plugin store's copy in `target` that index-3.json lists, checked: each
    plugin's "files" and the pictures its "pictures" names (the Chinese screenshot.zh.png, which
    is not among the files). Raises when one is missing or is not the listed one; returns the
    index and how many files there are."""
    index = json.loads((target / "index-3.json").read_bytes())
    files = 0
    for plugin in index["plugins"]:
        for listed in plugin["files"] + list(plugin.get("pictures", {}).values()):
            path = target / index["commit"] / "plugins" / plugin["id"] / listed["name"]
            if hashlib.sha256(path.read_bytes()).hexdigest() != listed["sha256"]:
                raise ValueError(f"{path.relative_to(target)} is not the file index-3.json lists")
            files += 1
    return index, files


def plugin_store(out):
    """<out>/plugins: the plugin store at the app's third address (SITE and file_urls in
    crates/core/src/plugins.rs), for networks that reach neither GitHub nor jsDelivr. It is the
    plugin repository's branch "index" as it is: index-3.json, index.json, their .sig files and
    <commit>/plugins/<id>/<files>. Raises when a file the index lists is missing or is not the
    listed one (`store_files`); returns what it copied."""
    # Keep the checkout (including Git for Windows' read-only pack files) outside the site.
    with tempfile.TemporaryDirectory(prefix="pecofence-plugins-") as folder:
        target = Path(folder)
        subprocess.run(["git", "clone", "--quiet", "--no-checkout", "--template=", "--depth", "1", "--branch", "index",
                        f"{PLUGINS}.git", str(target)], check=True, timeout=300)
        # The signatures and hashes cover the stored bytes. Clone-local attributes take precedence
        # over attributes distributed with the feed or configured on the build machine.
        info = target / ".git" / "info"
        info.mkdir(exist_ok=True)
        (info / "attributes").write_text("* -text -filter -ident -working-tree-encoding\n",
                                         encoding="ascii", newline="\n")
        subprocess.run(["git", "-C", str(target), "checkout", "--quiet", "--force", "HEAD"], check=True, timeout=300)
        for name in ("index-3.json", "index-3.json.sig", "index.json", "index.json.sig"):
            if not (target / name).is_file():
                raise ValueError(f"the branch has no {name}")
        index, files = store_files(target)
        shutil.copytree(target, out / "plugins", symlinks=True, ignore=shutil.ignore_patterns(".git"))
    return f"{len(index['plugins'])} plugins, {files} files at {index['commit']}, serial {index['serial']}"


def store_note_codes(languages, folder=None):
    """The languages whose update card line goes into update.json: the website's, then every
    other language that has a Store notes file in this checkout (docs/store/v2-i18n). Such a
    language is a display language of the program without pages here (Turkish, Polish), and its user
    asks this file like everybody else when GitHub cannot be reached."""
    codes = [language["code"] for language in languages]
    for path in sorted((folder or ROOT / "docs/store/v2-i18n").glob("*.json")):
        # The Store notes name English en-US.
        code = "en" if path.stem == "en-US" else path.stem
        if code not in codes:
            codes.append(code)
    return codes


def latest_release(repository, languages, origin, notes_folder=None):
    """update.json: what the app asks when GitHub's API gives it no answer (`parse_site_update`
    in crates/core/src/updates.rs). It is built from the latest *published* release, read from
    GitHub now, never from this checkout's version: a version shows up here only once its
    installers exist. `notes` holds the first point of that tag's Store notes per language (the
    line of the app's update card), for the languages of `store_note_codes`; the app builds the
    setup's address and the page itself.
    `zip` is the size of the portable ZIP in bytes: the ZIP edition replaces its own files with
    that file and takes no download of another size."""
    name = repository.removeprefix("https://github.com/")
    release = json.loads(fetch(f"https://api.github.com/repos/{name}/releases/latest"))
    tag = release["tag_name"]
    version = tag.removeprefix("v")
    assets = {asset["name"]: asset["size"] for asset in release["assets"]}
    if f"pecofence-v{version}-x64-portable.zip" not in assets:
        raise ValueError(f"release {tag} has no portable ZIP")
    notes = {}
    for code in store_note_codes(languages, notes_folder):
        # The Store notes name English en-US.
        url = (f"https://raw.githubusercontent.com/{name}/{tag}/docs/store/v2-i18n/"
               f"{'en-US' if code == 'en' else code}.json")
        try:
            text = json.loads(fetch(url))["releaseNotes"]
        except urllib.error.HTTPError as error:
            if error.code != 404:
                raise
            continue  # no Store notes in this language: the card says something general
        # The first line after the heading, without its bullet (`store_notes_line` in the app).
        points = (line.strip().lstrip("·•・-*").strip() for line in text.splitlines()[1:])
        line = next((point for point in points if point), "")
        if line:
            notes[code] = line
    return {"version": version, "setup": f"pecofence-v{version}-x64-setup.exe" in assets,
            "zip": assets[f"pecofence-v{version}-x64-portable.zip"],
            "page": f"{origin}/#download", "notes": notes}


def render(template, values, strings):
    def replace(match):
        kind, key, simple = match.groups()
        if simple:
            return values[simple]
        text = strings[key]
        return text if kind == "raw" else html.escape(text, quote=True)
    return PLACEHOLDER.sub(replace, template)


def feature_fences(strings, root):
    """One card per feature: the recording, replaced by site.js with the manual's animation of
    the feature (manual/?only=<lesson>&embed), and a link to the lesson's steps."""
    parts = []
    guide = html.escape(strings["features.guide"])
    for name, icon in zip(FEATURES, FEATURE_ICONS):
        title = html.escape(strings[f"feature.{name}.title"])
        lesson = FEATURE_LESSONS[name]
        parts.append(f'''      <article id="feature-{name}" class="feature-card clip feature-{name}">
        <div class="feature-copy">
          <div class="feature-heading">
            <span class="feature-icon"><svg class="icon" aria-hidden="true"><use href="#i-{icon}"/></svg></span>
            <h3>{title}</h3>
          </div>
          <div class="feature-text">
            <p>{strings[f"feature.{name}.text"]}</p>
            <a class="text-link" href="manual/#{lesson}">{guide}<svg class="icon" aria-hidden="true"><use href="#i-arrow"/></svg></a>
          </div>
        </div>
        <div class="feature-media">
          <video aria-label="{title}" controls muted loop playsinline preload="none" poster="{root}assets/{name}.jpg" width="1290" height="726">
            <source src="{root}assets/{name}.mp4" type="video/mp4">
            <img class="poster" src="{root}assets/{name}.jpg" alt="{title}" width="1290" height="726">
          </video>
          <iframe class="feature-demo" title="{title}" data-src="manual/?only={lesson}&amp;embed" loading="lazy" hidden></iframe>
        </div>
      </article>''')
    return "\n".join(parts)


def feature_tabs(strings):
    return "\n".join(
        f'<button id="tab-{name}" type="button" role="tab" aria-controls="feature-{name}" '
        f'aria-selected="{str(index == 0).lower()}" tabindex="{0 if index == 0 else -1}">'
        f'<svg class="icon" aria-hidden="true"><use href="#i-{icon}"/></svg>'
        f'<span>{html.escape(strings[f"feature.{name}.title"])}</span></button>'
        for index, (name, icon) in enumerate(zip(FEATURES, FEATURE_ICONS))
    )


def detail_items(strings, prefix="detail", names=DETAILS, icons=DETAIL_ICONS):
    return "\n".join(
        f'        <div><dt><span class="detail-icon"><svg class="icon" aria-hidden="true">'
        f'<use href="#i-{icon}"/></svg></span><br>{html.escape(strings[f"{prefix}.{name}.title"])}</dt>'
        f'<dd>{html.escape(strings[f"{prefix}.{name}.text"])}</dd></div>'
        for name, icon in zip(names, icons)
    )


def remove_readonly_file(func, path, error):
    # A previous Windows build may have left read-only Git pack files in the output.
    if func is os.unlink and getattr(error, "winerror", None) == 5:
        mode = os.lstat(path).st_mode
        if stat.S_ISREG(mode) and not mode & stat.S_IWRITE:
            os.chmod(path, mode | stat.S_IWRITE)
            func(path)
            return
    raise error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", default=str(ROOT / "dist/site"))
    parser.add_argument("--base", default=None,
                        help="absolute origin for canonical URLs (default: https://<domain>)")
    parser.add_argument("--strict", action="store_true",
                        help="fail when a language is missing or its keys differ from en.json")
    args = parser.parse_args()
    problems = []
    out = Path(args.out).resolve()
    config = json.loads((SITE / "site.json").read_text(encoding="utf-8"))
    origin = (args.base or f"https://{config['domain']}").rstrip("/")
    repository = config["repository"].rstrip("/")
    docs = f"{repository}/blob/main/docs"
    template = (SITE / "template.html").read_text(encoding="utf-8")
    header = (SITE / "partials/header.html").read_text(encoding="utf-8")
    footer = (SITE / "partials/footer.html").read_text(encoding="utf-8")
    not_found = (SITE / "404.html").read_text(encoding="utf-8")
    # Content hash appended to the stylesheet and script URLs so browsers pick up new
    # versions immediately despite the CDN's cache lifetime.
    asset_version = hashlib.sha256(
        (SITE / "assets/base.css").read_bytes() + (SITE / "assets/site.css").read_bytes()
        + (SITE / "assets/site.js").read_bytes() + (SITE / "assets/mark.svg").read_bytes()
        + (SITE / "assets/compare.css").read_bytes()
    ).hexdigest()[:10]
    languages = config["languages"]
    english = json.loads((SITE / "i18n/en.json").read_text(encoding="utf-8"))

    if out.exists():
        # --out is user supplied; only replace a generated site within the workspace.
        if not out.is_relative_to(ROOT) or out == ROOT or out == SITE or SITE in out.parents:
            raise SystemExit(f"Refusing to replace a directory outside the build workspace: {out}")
        if not (out / "index.html").exists():
            raise SystemExit(f"Refusing to replace a directory without a generated index.html: {out}")
        shutil.rmtree(out, onexc=remove_readonly_file)
    shutil.copytree(SITE / "assets", out / "assets")
    # JSON Schemas referenced from config files (`$schema`); see docs/RELEASING.md.
    if (SITE / "schema").is_dir():
        shutil.copytree(SITE / "schema", out / "schema")
    for language in languages:
        hero = ROOT / "docs/assets" / f"hero-{language['code']}.png"
        if hero.exists():
            shutil.copy2(hero, out / "assets" / hero.name)

    alternates = "\n".join(
        f'<link rel="alternate" hreflang="{lang["code"]}" href="{origin}/{lang["dir"]}">' for lang in languages
    ) + f'\n<link rel="alternate" hreflang="x-default" href="{origin}/">'

    # The comparison page exists only for the languages that have site/compare/<code>.json.
    compare_languages = [lang for lang in languages if (SITE / "compare" / f"{lang['code']}.json").exists()]
    compare_template = (SITE / "compare.html").read_text(encoding="utf-8")

    urls = []
    for language in languages:
        code, directory = language["code"], language["dir"]
        compare = (json.loads((SITE / "compare" / f"{code}.json").read_text(encoding="utf-8"))
                   if language in compare_languages else None)

        def compare_links(home, current=""):
            # The header's and the footer's link to the comparison page, empty where the language has none.
            if not compare:
                return {"compare_nav": "", "compare_link": ""}
            link = f'href="{home}compare/"{current}>{html.escape(compare["nav"])}</a>'
            return {"compare_nav": f'<a class="nav-compare" {link}', "compare_link": f"<li><a {link}</li>"}
        hero = ROOT / "docs/assets" / f"hero-{code}.png"
        if not hero.is_file():
            raise SystemExit(f"Missing localized share image: {hero}")
        hero_version = hashlib.sha256(hero.read_bytes()).hexdigest()[:10]
        path = SITE / "i18n" / f"{code}.json"
        strings = dict(english)
        if path.exists():
            translated = json.loads(path.read_text(encoding="utf-8"))
            missing = sorted(set(english) - set(translated))
            extra = sorted(set(translated) - set(english))
            if missing or extra:
                problems.append(f"{path.name}: missing {missing or 'none'}, unexpected {extra or 'none'}")
            strings.update({key: value for key, value in translated.items() if key in english})
        else:
            problems.append(f"no strings for {code}, using English")
        root = "../" if directory else ""

        def language_options(href):
            return "\n".join(
                f'        <option value="{lang["code"]}" data-href="{href(lang)}"{" selected" if lang is language else ""}>'
                f'{html.escape(lang["name"])}</option>'
                for lang in languages
            )
        canonical = f"{origin}/{directory}"
        hero_image = f"{origin}/assets/hero-{code}.png?v={hero_version}"
        # schema.org data for search engines; "</" is escaped so the JSON cannot close the script tag.
        structured_data = json.dumps({
            "@context": "https://schema.org",
            "@type": "SoftwareApplication",
            "name": "PecoFence",
            "description": strings["meta.description"],
            "url": canonical,
            "image": hero_image,
            "inLanguage": code,
            "applicationCategory": "UtilitiesApplication",
            "operatingSystem": "Windows 10, Windows 11",
            "isAccessibleForFree": True,
            "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
            "license": "https://www.apache.org/licenses/LICENSE-2.0",
            "downloadUrl": STORE,
            "sameAs": [repository, STORE],
        }, ensure_ascii=False).replace("</", "<\\/")
        values = {
            "lang": code,
            "root": root,
            "origin": origin,
            "canonical": canonical,
            "hero_image": hero_image,
            "structured_data": structured_data,
            "alternates": alternates,
            "og_locale": OG_LOCALES.get(code, code.replace("-", "_")),
            "repository": repository,
            "releases": f"{repository}/releases/latest",
            "docs": docs,
            # The README section SignPath Foundation asks every signed project to show; the heading
            # stays English in every translation, so the anchor is the same.
            "signing_policy": (f"{repository}#code-signing-policy" if code == "en"
                               else f"{docs}/readme/README.{code}.md#code-signing-policy"),
            "features": feature_fences(strings, root),
            "feature_tabs": feature_tabs(strings),
            "details": detail_items(strings),
            "tools": detail_items(strings, "tool", TOOLS, TOOL_ICONS),
            # The home page's band that leads to the comparison page.
            "compare_band": (
                '  <section class="section container compare-band-section" aria-labelledby="compare-band-title">\n'
                '    <div class="compare-band">\n'
                f'      <div><h2 id="compare-band-title">{html.escape(compare["band_title"])}</h2>'
                f'<p>{html.escape(compare["band_text"])}</p></div>\n'
                f'      <a class="button" href="compare/">{html.escape(compare["band_button"])}'
                '<svg class="icon" aria-hidden="true"><use href="#i-arrow"/></svg></a>\n'
                '    </div>\n  </section>\n') if compare else "",
            "year": str(datetime.date.today().year),
            "v": asset_version,
        }
        # Header and footer as on the home page (links relative to it) ...
        chrome = {"home": "", "manual": "manual/", "manual_current": "", **compare_links(""),
                  "language_options": language_options(lambda lang: f"{root}{lang['dir']}")}
        values["header"] = render(header, {**values, **chrome}, strings)
        values["footer"] = render(footer, {**values, **chrome}, strings)
        page = render(template, values, strings)
        target = out / directory / "index.html"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(page, encoding="utf-8", newline="\n")
        urls.append(f"{origin}/{directory}")

        # The 404 page Cloudflare Pages shows for a missing path under <dir>. It can be
        # served at any depth, so its links start at the site root.
        chrome = {"root": "/", "home": f"/{directory}", "manual": f"/{directory}manual/", "manual_current": "",
                  **compare_links(f"/{directory}"),
                  "language_options": language_options(lambda lang: f"/{lang['dir']}")}
        parts = {"header": render(header, {**values, **chrome}, strings),
                 "footer": render(footer, {**values, **chrome}, strings)}
        (out / directory / "404.html").write_text(
            render(not_found, {**values, **chrome, **parts}, strings), encoding="utf-8", newline="\n")

        # ... and on the manual at <dir>manual/, one level down.
        up = "../" + root
        chrome = {"root": up, "home": "../", "manual": "./", "manual_current": ' aria-current="page"',
                  **compare_links("../"),
                  "language_options": language_options(lambda lang: f"{up}{lang['dir']}manual/")}
        parts = {
            "head": "\n".join(
                [f'<link rel="canonical" href="{origin}/{directory}manual/">']
                + [f'<link rel="alternate" hreflang="{lang["code"]}" href="{origin}/{lang["dir"]}manual/">' for lang in languages]
                + [f'<link rel="alternate" hreflang="x-default" href="{origin}/manual/">',
                   f'<link rel="stylesheet" href="{up}assets/base.css?v={asset_version}">',
                   f'<script src="{up}assets/site.js?v={asset_version}" defer></script>']),
            "header": render(header, {**values, **chrome}, strings),
            "footer": render(footer, {**values, **chrome}, strings),
        }
        if code == "zh-CN":
            data = {"page": {}, "stage": {}}
        else:
            data = manual_i18n.load(code)
            page_keys, stage = manual_i18n.source_strings()
            missing = (sum(not data["page"].get(k) for k in page_keys) + sum(not data["stage"].get(k) for k in stage)
                       + sum(not data.get("keys", {}).get(k) for k in manual_i18n.key_names()))
            if missing:
                problems.append(f"manual/i18n/{code}.json: {missing} untranslated strings (shown in Chinese)")
        manual_i18n.build(out / directory / "manual", code, data, manual_i18n.fill(parts))
        urls.append(f"{origin}/{directory}manual/")

        # The comparison page at <dir>compare/, also one level down.
        if compare:
            escape = html.escape
            # The language picker lists only the languages that have this page.
            options = "\n".join(
                f'        <option value="{lang["code"]}" data-href="{up}{lang["dir"]}compare/"'
                f'{" selected" if lang is language else ""}>{escape(lang["name"])}</option>'
                for lang in compare_languages)
            chrome = {"root": up, "home": "../", "manual": "../manual/", "manual_current": "",
                      **compare_links("../", ' aria-current="page"'), "language_options": options}
            page_values = {
                **values, **chrome,
                "canonical": f"{origin}/{directory}compare/",
                "alternates": "\n".join(
                    [f'<link rel="alternate" hreflang="{lang["code"]}" href="{origin}/{lang["dir"]}compare/">'
                     for lang in compare_languages]
                    + [f'<link rel="alternate" hreflang="x-default" href="{origin}/compare/">']),
                "header": render(header, {**values, **chrome}, strings),
                "footer": render(footer, {**values, **chrome}, strings),
                "c_table": "      <thead><tr>" + "".join(f"<th>{escape(name)}</th>" for name in compare["columns"])
                           + "</tr></thead>\n      <tbody>\n" + "\n".join(
                    "        <tr>" + "".join(f"<td>{escape(cell)}</td>" for cell in row) + "</tr>"
                    for row in compare["rows"]) + "\n      </tbody>",
                "c_extras": "\n".join(f"    <li>{escape(text)}</li>" for text in compare["extras"]),
                "c_faq": "\n".join(f'  <div class="compare-question"><h3>{escape(q)}</h3><p>{escape(a)}</p></div>'
                                   for q, a in compare["faq"]),
            }
            for key in ("title", "description", "h1", "lead", "checked", "table_title", "extras_title",
                        "faq_title", "get", "manual", "source"):
                page_values[f"c_{key}"] = escape(compare[key])
            target = out / directory / "compare" / "index.html"
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(render(compare_template, page_values, strings), encoding="utf-8", newline="\n")
            urls.append(f"{origin}/{directory}compare/")

    # The app's second source for its update check. A deployment replaces the whole site, so
    # --strict fails without it rather than publish a site that lost the file.
    try:
        update = latest_release(repository, languages, origin)
        (out / "update.json").write_text(
            json.dumps(update, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
        print(f"update.json: version {update['version']}, lines for {len(update['notes'])} languages")
    except (OSError, ValueError, KeyError) as error:
        problems.append(f"update.json not written, the latest release could not be read from GitHub: {error}")

    # The plugin store's copy, for the same reason: --strict fails without it, and the site keeps
    # the copy it has.
    try:
        print(f"plugins/: {plugin_store(out)}")
        (out / "_headers").write_text(HEADERS, encoding="utf-8", newline="\n")
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        shutil.rmtree(out / "plugins", ignore_errors=True)
        problems.append(f"plugins/ not written, the plugin store could not be copied from {PLUGINS}: {error}")

    (out / "CNAME").write_text(config["domain"] + "\n", encoding="utf-8")
    (out / ".nojekyll").write_text("", encoding="utf-8")
    # IndexNow (Bing, Yandex and others): the key file proves the site owns the key that
    # the deployment workflow submits the sitemap's URLs with.
    (out / f"{config['indexnow_key']}.txt").write_text(config["indexnow_key"], encoding="utf-8")
    (out / "robots.txt").write_text(f"User-agent: *\nAllow: /\nSitemap: {origin}/sitemap.xml\n", encoding="utf-8")
    (out / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
        + "".join(f"  <url><loc>{url}</loc></url>\n" for url in urls) + "</urlset>\n", encoding="utf-8")
    total = sum(p.stat().st_size for p in out.rglob("*") if p.is_file())
    print(f"built {len(urls)} pages into {out} ({total / 1024 / 1024:.1f} MiB)")
    if "YOUR-ACCOUNT" in repository:
        problems.append("site/site.json still has the placeholder repository URL")
    for problem in problems:
        print(f"warning: {problem}")
    if problems and args.strict:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
