"""Quick checks before a change is handed over: python scripts/check.py [--ui] [--no-clippy]

On Windows: format, clippy, all unit tests, translations, README translations, services.
Elsewhere the app cannot run: clippy checks the Windows target through cargo-xwin, and the
unit tests are those of the crates without Windows APIs.

--ui         also the settings page tests in a headless browser (about 100 seconds)
--no-clippy  leave clippy out
"""
import argparse
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WINDOWS = sys.platform == "win32"
LINT = ["--workspace", "--all-targets", "--", "-D", "warnings"]
PORTABLE_TESTS = ["-p", "pecofence-core", "-p", "pecofence-ipc", "-p", "pecofence-plugin-host",
                  "--features", "pecofence-ipc/describe"]


def cargo_env():
    env = dict(os.environ)
    if WINDOWS:
        return env
    # Build scripts run on this machine and need its compiler, also where `cc` is something else.
    if Path("/usr/bin/gcc").exists():
        version = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
        host = version.split("host: ")[1].split()[0].replace("-", "_")
        env.pop("CC", None)
        env[f"CC_{host}"] = env[f"CARGO_TARGET_{host.upper()}_LINKER"] = "/usr/bin/gcc"
    env["XWIN_ACCEPT_LICENSE"] = "1"
    # As in wintest/build.sh: an own cargo-xwin cache folder per checkout, the SDK stays shared.
    sdk = Path.home() / ".cache/cargo-xwin/xwin"
    if sdk.is_dir():
        cache = ROOT / "target/xwin-cache"
        cache.mkdir(parents=True, exist_ok=True)
        if not (cache / "xwin").exists():
            (cache / "xwin").symlink_to(sdk)
        env["XWIN_CACHE_DIR"] = str(cache)
    return env


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--ui", action="store_true")
    parser.add_argument("--no-clippy", action="store_true")
    args = parser.parse_args()

    clippy = ["cargo", "clippy"] if WINDOWS else ["cargo", "xwin", "clippy", "--target", "x86_64-pc-windows-msvc"]
    steps = [
        ("format", ["cargo", "fmt", "--all", "--check"], ROOT),
        ("translations", [sys.executable, "scripts/check-locales.py"], ROOT),
        ("README translations", [sys.executable, "scripts/check-readme-translations.py"], ROOT),
        ("feedback service", ["node", "--test"], ROOT / "services/feedback"),
        ("usage service", ["node", "--test"], ROOT / "services/usage"),
        ("unit tests", ["cargo", "test", *(["--workspace"] if WINDOWS else PORTABLE_TESTS)], ROOT),
    ]
    if not args.no_clippy:
        steps.append(("clippy", clippy + LINT, ROOT))
    if args.ui:
        steps.append(("settings page", ["node", "scripts/test-settings-ui.mjs", "--run"], ROOT))

    env = cargo_env()
    failed = []
    for name, command, folder in steps:
        start = time.monotonic()
        try:
            run = subprocess.run(command, cwd=folder, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                 text=True, encoding="utf-8", errors="replace")
            ok, output = run.returncode == 0, run.stdout
        except FileNotFoundError:
            ok, output = False, f"{command[0]} is not installed"
        print(f"{'ok  ' if ok else 'FAIL'} {name} ({time.monotonic() - start:.0f}s)", flush=True)
        if not ok:
            failed.append(name)
            print("$ " + " ".join(command))
            print("\n".join(output.splitlines()[-60:]), flush=True)
    print("Failed: " + ", ".join(failed) if failed else "All checks passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
