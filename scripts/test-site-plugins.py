"""build-site.py's check of the plugin store's copy (store_files): every file an index entry
lists is there and is the listed one, the pictures of its "pictures" field too.
Usage: python scripts/test-site-plugins.py"""
import hashlib
import importlib.util
import json
import tempfile
from pathlib import Path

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
            data = f"{plugin}/{name}".encode()
            (folder / name).write_bytes(data)
            return {"name": name, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        entry = {"id": plugin, "files": [listed(name) for name in files]}
        if pictures:
            entry["pictures"] = {key: listed(name) for key, name in pictures.items()}
        entries.append(entry)
    (root / "index-3.json").write_text(json.dumps({"commit": COMMIT, "serial": 1, "plugins": entries}))


def refused(root):
    try:
        build_site.store_files(root)
    except (OSError, ValueError) as error:
        return type(error).__name__
    return None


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
    print("OK: the store copy's files and pictures are checked")


if __name__ == "__main__":
    main()
