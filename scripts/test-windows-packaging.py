"""Verify packaged bytes and exercise the real installer under a unique test identity.

Run after make-windows.ps1. Requires Python 3.11+ and Inno Setup 7. Never installs
the production setup EXE or launches PecoFence. Reports/logs stay under .cache/.
"""
import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import time
import tomllib
import uuid
import winreg
import zipfile

ROOT = Path(__file__).resolve().parents[1]
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
PAYLOAD = {
    "pecofence.exe", "pecofence-cli.exe", "pecofence-watchdog.exe",
    "pecofence-shell.exe", "WebView2Loader.dll", "LICENSE",
    "LICENSE-WebView2Loader.txt", "THIRD-PARTY-LICENSES.txt", "README.md",
    "UPGRADING.md", "SKILL.md",
}
HIDDEN = subprocess.STARTUPINFO()
HIDDEN.dwFlags |= subprocess.STARTF_USESHOWWINDOW
HIDDEN.wShowWindow = 0


def digest(data):
    return hashlib.sha256(data).hexdigest()


def reg_value(key, name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as handle:
            return winreg.QueryValueEx(handle, name)[0]
    except FileNotFoundError:
        return None


def run(command, *, success=True):
    result = subprocess.run([str(arg) for arg in command], cwd=ROOT,
                            startupinfo=HIDDEN, capture_output=True, text=True,
                            encoding="utf-8", errors="replace", timeout=90)
    assert (result.returncode == 0) == success, (
        f"Exit {result.returncode}: {command}\n{result.stdout}\n{result.stderr}"
    )
    return result


def shell_folder(csidl):
    path = ctypes.create_unicode_buffer(260)
    shell = ctypes.WinDLL("shell32")
    shell.SHGetFolderPathW.argtypes = [wintypes.HWND, ctypes.c_int, wintypes.HANDLE,
                                      wintypes.DWORD, wintypes.LPWSTR]
    assert shell.SHGetFolderPathW(None, csidl, None, 0, path) == 0
    return Path(path.value)


def find_iscc(path):
    """Resolve the compiler exactly as make-windows.ps1 does."""
    script = str(ROOT / "scripts/find-iscc.ps1").replace("'", "''")
    argument = (path or "").replace("'", "''")
    # PowerShell 7's PSModulePath breaks module autoloading in Windows PowerShell 5.1.
    env = {k: v for k, v in os.environ.items() if k.upper() != "PSMODULEPATH"}
    result = subprocess.run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command",
                             f". '{script}'; Find-Iscc '{argument}'"], cwd=ROOT, env=env,
                            startupinfo=HIDDEN, capture_output=True, text=True,
                            encoding="utf-8", errors="replace", timeout=90)
    assert result.returncode == 0, f"Inno Setup 7 not found:\n{result.stdout}\n{result.stderr}"
    return result.stdout.strip().splitlines()[-1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target-dir", type=Path, default=ROOT / "target/package")
    parser.add_argument("--repository", default=os.getenv("GITHUB_REPOSITORY") or "DayuanJiang/PecoFence")
    parser.add_argument("--iscc", help="ISCC.exe; default: the ISCC variable, PATH, then common install folders")
    args = parser.parse_args()
    iscc = find_iscc(args.iscc)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    base = f"pecofence-v{version}-x64"
    dist = ROOT / "dist"
    payload = dist / ".staging" / f"{base}-installed"
    passed = []

    for suffix in ("portable.zip", "setup.exe"):
        asset = dist / f"{base}-{suffix}"
        expected = f"{digest(asset.read_bytes())}  {asset.name}\n"
        assert Path(str(asset) + ".sha256").read_text(encoding="utf-8") == expected
    assert set(p.name for p in payload.iterdir()) == PAYLOAD
    with zipfile.ZipFile(dist / f"{base}-portable.zip") as archive:
        assert set(archive.namelist()) == PAYLOAD, "Unexpected files or directories in ZIP"
        for name in ("pecofence.exe", "pecofence-cli.exe", "pecofence-watchdog.exe", "pecofence-shell.exe",
                     "WebView2Loader.dll"):
            portable_bytes = archive.read(name)
            assert portable_bytes == (payload / name).read_bytes(), f"Different binaries: {name}"
            source = (ROOT / "third_party/webview2/WebView2Loader.x64.dll" if name.endswith(".dll")
                      else args.target_dir / "release" / name)
            assert portable_bytes == source.read_bytes(), f"Stale payload: {name}"
    passed.append("ZIP and setup payloads, identical build outputs and both checksums")

    identity = uuid.uuid4().hex[:12]
    product_id = f"PecoFence.InstallerTest.{identity}"
    product_name = f"PecoFence Installer Test {identity}"
    uninstall_key = UNINSTALL + "\\" + product_id + "_is1"
    run_names = (product_id, product_id + ".legacy")
    stage = ROOT / ".cache" / f"installer-{identity}"
    stage.mkdir(parents=True)
    installed = stage / "installed copy"
    fixture = stage / "payload"
    shutil.copytree(payload, fixture)
    report = stage / "report.json"
    actual_startup = {name: reg_value(RUN, name) for name in ("PecoFence", "openFence")}
    assert reg_value(uninstall_key, "InstallLocation") is None
    assert all(reg_value(RUN, name) is None for name in run_names)
    desktop_link = shell_folder(0x10) / f"{product_name}.lnk"
    menu_group = shell_folder(0x02) / product_name
    assert not desktop_link.exists() and not menu_group.exists()

    def setup(exe, name, *extra, success=True):
        run([exe, "/SP-", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART",
             "/LANG=en", f"/LOG={stage / (name + '.log')}", *extra], success=success)

    def uninstall(name):
        location = reg_value(uninstall_key, "InstallLocation")
        if location is not None:
            exe = Path(location) / "unins000.exe"
            assert exe.is_file(), "Test uninstall entry exists but uninstaller is missing"
            setup(exe, name)
            # Inno's original uninstaller exits before its temporary child finishes.
            # Wait for our final callback, not just the launcher's process exit.
            log = stage / (name + ".log")
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                if log.is_file() and "PecoFence uninstall cleanup completed" in log.read_text(encoding="utf-8-sig", errors="replace"):
                    break
                time.sleep(0.1)
            else:
                raise AssertionError(f"Uninstaller did not finish; see {log}")
        assert reg_value(uninstall_key, "InstallLocation") is None, "Test uninstall entry remains"

    try:
        installers = []
        # Synthetic versions test upgrade policy without altering workspace versions.
        for number in (1, 2):
            test_version = f"0.0.{number}"
            run([iscc, "--quiet", f"--define=PayloadDir={fixture}",
                 f"--define=AppVersion={test_version}", f"--define=Repository={args.repository}",
                 f"--define=TestIdentity={identity}", f"--output-dir={stage}",
                 f"--output-filename=setup-{number}", ROOT / "packaging/inno/pecofence.iss"])
            installers.append(stage / f"setup-{number}.exe")
        old, new = installers

        unowned = stage / "unowned"
        unowned.mkdir()
        (unowned / "keep.txt").write_text("unchanged", encoding="utf-8")
        setup(old, "reject-unowned", f"/DIR={unowned}", success=False)
        assert [p.name for p in unowned.iterdir()] == ["keep.txt"]
        assert reg_value(uninstall_key, "InstallLocation") is None
        passed.append("an unrelated nonempty folder is not overwritten")

        # Exercise the same AppMutex mechanism with a unique name, never the real app.
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.CreateMutexW.argtypes = [ctypes.c_void_p, wintypes.BOOL, wintypes.LPCWSTR]
        kernel.CreateMutexW.restype = wintypes.HANDLE
        kernel.CloseHandle.argtypes = [wintypes.HANDLE]
        mutex = kernel.CreateMutexW(None, False, "Local\\" + product_id)
        assert mutex
        try:
            setup(old, "reject-running", f"/DIR={installed}", success=False)
            assert not (installed / "pecofence.exe").exists()
        finally:
            kernel.CloseHandle(mutex)
        passed.append("a running app blocks setup without forced termination")

        setup(old, "install", f"/DIR={installed}", "/TASKS=desktopicon")
        assert Path(reg_value(uninstall_key, "InstallLocation")) == installed
        assert reg_value(uninstall_key, "DisplayVersion") == "0.0.1"
        assert reg_value(uninstall_key, "URLUpdateInfo") == f"https://github.com/{args.repository}/releases"
        assert all(reg_value(RUN, name) is None for name in run_names), "Setup enabled autostart"
        assert desktop_link.is_file() and (menu_group / f"{product_name}.lnk").is_file()
        for name in PAYLOAD:
            assert (installed / name).read_bytes() == (payload / name).read_bytes()
        passed.append("per-user install, exact payload, shortcuts, fork links and no setup autostart")

        setup(new, "reject-relocation", f"/DIR={stage / 'other install'}", success=False)
        assert not (stage / "other install/pecofence.exe").exists()
        passed.append("upgrade refuses to move the installation directory")

        retained = {}
        for name in ("config/config.json", "data/logs/keep.log", "user-file.txt"):
            path = installed / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("user data retained", encoding="utf-8")
            retained[path] = path.read_bytes()
        # Prove installed program files really are replaced on upgrade.
        (installed / "pecofence-cli.exe").write_bytes(b"stale binary fixture")
        setup(new, "upgrade")
        assert Path(reg_value(uninstall_key, "InstallLocation")) == installed
        assert reg_value(uninstall_key, "DisplayVersion") == "0.0.2"
        assert (installed / "pecofence-cli.exe").read_bytes() == (payload / "pecofence-cli.exe").read_bytes()
        assert all(p.read_bytes() == data for p, data in retained.items())
        assert len(list(installed.glob("unins*.exe"))) == 1
        passed.append("upgrade reuses directory/uninstaller, replaces binaries and preserves added data")

        setup(old, "reject-downgrade", success=False)
        assert reg_value(uninstall_key, "DisplayVersion") == "0.0.2"
        passed.append("numeric version downgrade is blocked")

        # The in-app updater: setup waits for the exiting app, then starts it again; a failed
        # update starts the old copy instead. Test installers only log the start.
        def log_of(name):
            return (stage / f"{name}.log").read_text(encoding="utf-8-sig", errors="replace")

        start_line = f"would start {installed / 'pecofence.exe'}"
        assert "would start" not in log_of("upgrade"), "a plain silent upgrade started the app"
        # (Its 6 s run while setup still starts, which can take seconds on a busy CI machine.)
        exiting = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(6)"],
                                   startupinfo=HIDDEN)
        setup(new, "update", f"/UPDATE={exiting.pid}")
        assert exiting.poll() is not None, "setup did not wait for the app"
        waited = re.search(r"Update: waited (\d+) ms", log_of("update"))
        assert waited and int(waited.group(1)) >= 2000, "setup did not wait for the app"
        assert log_of("update").count("would start") == 1 and start_line in log_of("update")
        setup(old, "update-refused", "/UPDATE=0", success=False)
        assert log_of("update-refused").count("would start") == 1
        assert start_line in log_of("update-refused")
        passed.append("an update waits for the app, then restarts it once; a failed one restarts the old copy")

        # The app crashed as it quit for the update, and its watchdog started it again (0.5.6):
        # setup ends both, known by their paths. ping.exe stands in for them, never PecoFence.
        elsewhere = stage / "zip copy"
        elsewhere.mkdir()
        stand_ins = [installed / "pecofence-watchdog.exe", installed / "pecofence.exe", elsewhere / "pecofence.exe"]
        for exe in stand_ins:
            # (Windows Defender can still hold a file that setup has just written.)
            deadline = time.monotonic() + 30
            while True:
                try:
                    shutil.copyfile(Path(os.environ["SystemRoot"]) / "System32/PING.EXE", exe)
                    break
                except PermissionError:
                    if time.monotonic() > deadline:
                        raise
                    time.sleep(0.2)
        running = [subprocess.Popen([exe, "-n", "60", "127.0.0.1"], startupinfo=HIDDEN, stdout=subprocess.DEVNULL)
                   for exe in stand_ins]
        try:
            crashed = subprocess.Popen([sys.executable, "-c", ""], startupinfo=HIDDEN)
            crashed.wait()
            setup(new, "update-restarted", f"/UPDATE={crashed.pid},{running[0].pid}")
            assert "is running again" in log_of("update-restarted")
            assert running[0].poll() is not None and running[1].poll() is not None, "setup left the old app running"
            assert running[2].poll() is None, "setup ended a copy that is not the installed one"
            assert (installed / "pecofence.exe").read_bytes() == (payload / "pecofence.exe").read_bytes()
        finally:
            for process in running:
                process.kill()
        passed.append("an app that its watchdog started again is ended for the update; another copy goes on")

        other_command = f'"{stage / "another copy/pecofence.exe"}"'
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, RUN) as key:
            winreg.SetValueEx(key, run_names[0], 0, winreg.REG_SZ, f'"{installed / "pecofence.exe"}"')
            winreg.SetValueEx(key, run_names[1], 0, winreg.REG_SZ, other_command)
        uninstall("uninstall")
        assert not any((installed / name).exists() for name in PAYLOAD)
        assert not desktop_link.exists() and not menu_group.exists()
        assert all(p.read_bytes() == data for p, data in retained.items())
        assert reg_value(RUN, run_names[0]) is None
        assert reg_value(RUN, run_names[1]) == other_command
        passed.append("uninstall removes managed files/shortcuts, keeps data and another copy's startup entry")

        # A folder an older ZIP was extracted into (the default directory, for some users).
        extracted = stage / "extracted zip"
        extracted.mkdir()
        (extracted / "pecofence.exe").write_bytes(b"older ZIP build fixture")
        (extracted / "config").mkdir()
        (extracted / "config/config.json").write_text("portable config", encoding="utf-8")
        setup(new, "adopt-zip-folder", f"/DIR={extracted}")
        assert Path(reg_value(uninstall_key, "InstallLocation")) == extracted
        assert (extracted / "pecofence.exe").read_bytes() == (payload / "pecofence.exe").read_bytes()
        assert (extracted / "config/config.json").read_text(encoding="utf-8") == "portable config"
        passed.append("a folder holding an extracted ZIP is upgraded in place and keeps its files")

        # Deleting the folder by hand must not pin later installs to the stale registration.
        shutil.rmtree(extracted)
        relocated = stage / "new location"
        setup(new, "reinstall-after-deleted-folder", f"/DIR={relocated}")
        assert Path(reg_value(uninstall_key, "InstallLocation")) == relocated
        uninstall("uninstall-reinstalled")
        assert not (relocated / "pecofence.exe").exists()
        passed.append("a registration whose folder was deleted does not block a new location")
    finally:
        # The only persistent writes outside .cache belong to this generated test ID.
        try:
            uninstall("cleanup")
        finally:
            with winreg.CreateKey(winreg.HKEY_CURRENT_USER, RUN) as key:
                for name in run_names:
                    try:
                        winreg.DeleteValue(key, name)
                    except FileNotFoundError:
                        pass
            assert {name: reg_value(RUN, name) for name in actual_startup} == actual_startup
            report.write_text(json.dumps({"passed": passed, "testIdentity": product_id}, indent=2), encoding="utf-8")
            print(f"{len(passed)} packaging/installer checks passed; report: {report}")


if __name__ == "__main__":
    main()
