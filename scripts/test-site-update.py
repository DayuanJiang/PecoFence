"""Check update.json's notes: the first point of the Store notes for every language that has
them, the website's languages and those with a Store notes file only (Turkish, Polish).
Usage: python scripts/test-site-update.py"""
import importlib.util
import io
import json
import tempfile
import urllib.error
from pathlib import Path
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("build_site", Path(__file__).with_name("build-site.py"))
build_site = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build_site)
REPOSITORY = "https://github.com/example/PecoFence"
SITE_LANGUAGES = [{"code": "zh-CN"}, {"code": "en"}, {"code": "ja"}]


def served(notes):
    """A fetch that answers as GitHub does for a release v9.9.9 whose tag has the Store notes
    `notes` (file name without .json -> text of releaseNotes); any other notes file is a 404."""
    asked = []

    def fetch(url):
        asked.append(url)
        if url.endswith("/releases/latest"):
            return json.dumps({"tag_name": "v9.9.9", "assets": [
                {"name": "pecofence-v9.9.9-x64-portable.zip", "size": 123},
                {"name": "pecofence-v9.9.9-x64-setup.exe", "size": 456}]})
        name = url.rsplit("/", 1)[1].removesuffix(".json")
        if "/v9.9.9/docs/store/v2-i18n/" in url and name in notes:
            return json.dumps({"releaseNotes": notes[name]})
        raise urllib.error.HTTPError(url, 404, "Not Found", None, io.BytesIO())
    return fetch, asked


def folder_with(names):
    """A stand-in for docs/store/v2-i18n of the checkout: one empty JSON file per name."""
    folder = Path(tempfile.mkdtemp(prefix="pf-site-update-"))
    for name in names:
        (folder / f"{name}.json").write_text("{}\n", encoding="utf-8")
    return folder


def main():
    checkout = folder_with(["en-US", "zh-CN", "ja", "tr"])
    # The website's languages first, in their order; then the language with a notes file only.
    codes = build_site.store_note_codes(SITE_LANGUAGES, checkout)
    assert codes == ["zh-CN", "en", "ja", "tr"], codes
    # A checkout without such a file names the website's languages alone.
    assert build_site.store_note_codes(SITE_LANGUAGES, folder_with(["en-US", "zh-CN", "ja"])) == ["zh-CN", "en", "ja"]

    fetch, asked = served({
        "zh-CN": "本次更新：\n· 第一条。\n· 第二条。",
        "en-US": "What's new in this update:\n• The first point.\n• The second point.",
        "tr": "Bu güncellemedeki yenilikler:\n\n• İlk madde.\n• İkinci madde.",
    })
    with patch.object(build_site, "fetch", fetch):
        update = build_site.latest_release(REPOSITORY, SITE_LANGUAGES, "https://example.org", checkout)
    assert update["version"] == "9.9.9" and update["setup"] is True and update["zip"] == 123, update
    # Turkish has no page on the website and gets its line all the same; English is asked as
    # en-US and kept as en; Japanese has no notes at this tag and is left out.
    assert update["notes"] == {"zh-CN": "第一条。", "en": "The first point.", "tr": "İlk madde."}, update["notes"]
    assert any(url.endswith("/v9.9.9/docs/store/v2-i18n/tr.json") for url in asked), asked
    assert any(url.endswith("/v9.9.9/docs/store/v2-i18n/en-US.json") for url in asked), asked

    # A notes file that came after the tag: the tag has none, so the language has no line.
    fetch, _ = served({"en-US": "What's new:\n• Only English."})
    with patch.object(build_site, "fetch", fetch):
        update = build_site.latest_release(REPOSITORY, SITE_LANGUAGES, "https://example.org", checkout)
    assert update["notes"] == {"en": "Only English."}, update["notes"]

    # The real checkout: every display language of the program that has Store notes is asked,
    # Turkish and Polish among them.
    site = json.loads((build_site.SITE / "site.json").read_text(encoding="utf-8"))["languages"]
    real = build_site.store_note_codes(site)
    assert "tr" in real and "pl" in real and "en" in real and "en-US" not in real, real
    assert real[:len(site)] == [language["code"] for language in site], real
    print(f"update.json notes: {len(real)} languages asked ({', '.join(real)})")


if __name__ == "__main__":
    main()
