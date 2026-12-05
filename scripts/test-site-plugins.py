"""Check the website's plugin store copy, including its checkout and file hashes.
Usage: python scripts/test-site-plugins.py"""
import hashlib
import importlib.util
import json
import os
import shutil
import stat
import subprocess
import tempfile
from pathlib import Path
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("build_site", Path(__file__).with_name("build-site.py"))
build_site = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build_site)
COMMIT = "c" * 40


def store(root, plugins):
    """A store copy in `root`: `plugins` maps an id to (names in "files", names in "pictures")."""
    entries = []
    for plugin, (files, pictures) in plugins.items():
        folder = root / COMMIT / "plugins" / plugin
        folder.mkdir(parents=True)

        def listed(name):
            data = f"{plugin}/{name}\n".encode()
            (folder / name).write_bytes(data)
            return {"name": name, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        entry = {"id": plugin, "files": [listed(name) for name in files]}
        if pictures:
            entry["pictures"] = {key: listed(name) for key, name in pictures.items()}
        entries.append(entry)
    (root / "index-3.json").write_text(
        json.dumps({"commit": COMMIT, "serial": 1, "plugins": entries}) + "\n", encoding="utf-8", newline="\n"
    )


def refused(root):
    try:
        build_site.store_files(root)
    except (OSError, ValueError) as error:
        return type(error).__name__
    return None


def check_checkout(root):
    source = root / "fixture.git"
    source.mkdir()
    store(source, {"plain": (["main.js"], {})})
    other_index_files = ("index-3.json.sig", "index.json", "index.json.sig")
    for name in other_index_files:
        (source / name).write_bytes(b"fixture\n")
    (source / ".gitattributes").write_bytes(b"*.sig text eol=crlf\n")
    relative = Path(COMMIT) / "plugins" / "plain" / "main.js"

    def git(*args):
        subprocess.run(["git", "-C", str(source), *args], check=True, capture_output=True)

    def commit():
        git("-c", "core.autocrlf=false", "add", "--", ".gitattributes", "index-3.json", *other_index_files,
            relative.as_posix())
        git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "-c", "commit.gpgsign=false", "commit", "-qm", "Plugin index fixture")

    out = root / "site"
    out.mkdir()
    attributes = root / "user-attributes"
    attributes.write_bytes(b"index*.json text eol=crlf\n")
    checkout_config = {
        "GIT_CONFIG_GLOBAL": str(root / "fixture.gitconfig"),
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_ATTR_NOSYSTEM": "1",
        "GIT_CONFIG_COUNT": "2",
        "GIT_CONFIG_KEY_0": "core.autocrlf", "GIT_CONFIG_VALUE_0": "true",
        "GIT_CONFIG_KEY_1": "core.attributesFile", "GIT_CONFIG_VALUE_1": str(attributes),
    }
    with patch.object(build_site, "PLUGINS", source.with_suffix("").as_uri()), patch.dict(os.environ, checkout_config):
        git("init", "-q", "--template=", "-b", "index")
        commit()
        build_site.plugin_store(out)
        for path in (relative, "index-3.json", *other_index_files):
            assert (out / "plugins" / path).read_bytes() == (source / path).read_bytes(), f"the checkout changed {path}"
        assert not (out / "plugins" / ".git").exists(), "Git metadata was copied into the site"

        (source / relative).write_bytes(b"does not match the index\n")
        commit()
        invalid = root / "invalid-site"
        invalid.mkdir()
        try:
            build_site.plugin_store(invalid)
        except ValueError:
            assert not (invalid / "plugins").exists(), "the copy exposed a plugin that failed validation"
        else:
            raise AssertionError("the copy accepted a plugin that failed validation")


def check_readonly_cleanup(root):
    old_site = root / "old-site"
    pack = old_site / "plugins" / ".git" / "objects" / "pack" / "pack-fixture.idx"
    pack.parent.mkdir(parents=True)
    pack.write_bytes(b"old Git metadata")
    pack.chmod(stat.S_IREAD)
    writable = root / "writable"
    writable.write_bytes(b"writable file")

    access_denied = PermissionError("access denied")
    access_denied.winerror = 5
    sharing_violation = PermissionError("sharing violation")
    sharing_violation.winerror = 32
    for operation, path, error in (
        (os.unlink, writable, access_denied),
        (os.unlink, pack.parent, access_denied),
        (os.unlink, pack, sharing_violation),
        (os.rmdir, pack, access_denied),
    ):
        try:
            build_site.remove_readonly_file(operation, path, error)
        except PermissionError as raised:
            assert raised is error and path.exists(), f"cleanup changed an unrelated failure for {path}"
        else:
            raise AssertionError(f"cleanup suppressed an unrelated failure for {path}")

    if os.name == "nt":
        shutil.rmtree(old_site, onexc=build_site.remove_readonly_file)
        assert not old_site.exists(), "read-only Git metadata prevented the site rebuild"
        print("OK: old Windows output with read-only Git metadata is removable")


def main():
    files = ["plugin.json", "main.js", "README.md", "screenshot.png"]
    plugins = {"both": (files, {"zh": "screenshot.zh.png"}), "english": (files, {}), "plain": (files[:3], {})}
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        store(root, plugins)
        index, count = build_site.store_files(root)
        assert (index["commit"], count) == (COMMIT, 12), f"4 files and the Chinese picture, 4, 3: {count}"
        chinese = root / COMMIT / "plugins" / "both" / "screenshot.zh.png"
        kept = chinese.read_bytes()
        chinese.write_bytes(b"another picture")
        assert refused(root) == "ValueError", "a Chinese picture that is not the listed one passed"
        chinese.unlink()
        assert refused(root) == "FileNotFoundError", "a missing Chinese picture passed"
        chinese.write_bytes(kept)
        assert refused(root) is None
        (root / COMMIT / "plugins" / "plain" / "main.js").write_bytes(b"changed")
        assert refused(root) == "ValueError", "a changed file passed"
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        check_checkout(root)
        check_readonly_cleanup(root)
    print("OK: the store copy preserves checked-out bytes and validates files and pictures")


if __name__ == "__main__":
    main()
