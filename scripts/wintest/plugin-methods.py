"""Run against real QuickJS, WebView2 and named pipes on a Windows desktop.

Usage: uv run --offline --no-project scripts/wintest/plugin-methods.py target/debug
"""
import concurrent.futures
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import uuid


def place_plugins(root):
    handlers = Path(__file__).parent / "assets" / "plugin-methods" / "handlers.js"
    for layer in ("light", "web", "legacy"):
        plugin = "method-" + layer
        dest = root / "config" / "plugins" / plugin / "1.0.0"
        dest.mkdir(parents=True)
        (dest.parent / "current.txt").write_text("1.0.0", encoding="ascii")
        manifest = dict(id=plugin, version="1.0.0", name={"en": plugin},
                        author="Test", minPecoFence="0.5.5")
        if layer == "legacy":
            (dest / "main.js").write_text('pf.show({rows:[{text:"Legacy view"}]});', encoding="utf-8")
        else:
            manifest["layer"] = layer
            manifest.update(api=2, permissions={"launch": True})
            manifest["methods"] = []
            for name in ("echo", "state", "hold", "release", "conflict", "invalid", "gesture", "missing",
                         "empty", "noResult", "nonFinite", "deepResult", "opaqueError", "serializeOnce"):
                args = {"type": "object"}
                if name == "echo":
                    args.update(required=["text"], properties={"text": {"type": "string"}})
                manifest["methods"].append(dict(name=name, description=name, inputSchema=args,
                    outputSchema=True if name in ("nonFinite", "noResult", "deepResult") else
                        {"type": {"state": "object", "empty": "null"}.get(name, "string")},
                    mutates=name in ("echo", "release")))
            if layer == "light":
                shutil.copyfile(handlers, dest / "main.js")
            else:
                shutil.copyfile(handlers, dest / "handlers.js")
                manifest["methods"].append(dict(name="reload", description="Reload this page", inputSchema=True,
                                                outputSchema=True, mutates=False))
                (dest / "index.html").write_text(
                    '<!doctype html><script src="handlers.js"></script><script>'
                    'pf.methods.handle("reload", () => { location.reload(); return new Promise(() => {}); });'
                    '</script>', encoding="utf-8")
                # If routing accidentally goes to the companion it gives a different answer.
                (dest / "main.js").write_text('pf.methods.handle("echo", () => "wrong runtime");', encoding="utf-8")
        (dest / "plugin.json").write_text(json.dumps(manifest), encoding="utf-8")


def until(check, seconds=15):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.1)
    raise AssertionError(f"condition did not become true within {seconds}s")


def exercise(cli, env):
    def invoke(*args, expect=None, stdin=None):
        proc = subprocess.run([cli, "--instance", env["PECOFENCE_INSTANCE"], *args], env=env,
                              input=stdin, capture_output=True, timeout=20)
        if expect:
            assert proc.returncode == {"usage": 2, "not_running": 3, "timeout": 4}.get(expect, 1) and not proc.stdout, (args, proc.stdout, proc.stderr)
            error = json.loads(proc.stderr)["error"]
            assert error["code"] == expect, (args, error)
            return error
        assert proc.returncode == 0, (args, proc.stderr.decode("utf-8", "replace"))
        return json.loads(proc.stdout)

    def call(plugin, fence, method, args=None, expect=None):
        return invoke("plugin", "call", plugin, method, "--fence", fence, "--json",
                      json.dumps(args if args is not None else {}), expect=expect)

    def ready(plugin, fence):
        try:
            return call(plugin, fence, "state")["calls"] == 0
        except AssertionError as e:
            if "plugin_not_ready" not in str(e):
                raise
            return False

    until(lambda: subprocess.run([cli, "--instance", env["PECOFENCE_INSTANCE"], "status"],
                                 env=env, capture_output=True).returncode == 0)
    installed = {p["pluginId"]: p for p in invoke("plugin", "list")}
    assert not installed["method-legacy"]["hasMethods"]
    assert invoke("plugin", "describe", "method-legacy")["methods"] == []
    legacy = invoke("fence", "create", "--script", "plugin:method-legacy")["fence"]["id"]
    until(lambda: invoke("fence", "get", legacy)["script"].get("output") == "Legacy view")
    invoke("fence", "delete", legacy)
    invoke("plugin", "describe", "absent", expect="plugin_not_found")
    for layer in ("light", "web"):
        plugin = "method-" + layer
        assert installed[plugin]["hasMethods"] and installed[plugin]["version"] == "1.0.0"
        methods = invoke("plugin", "describe", plugin)["methods"]
        assert next(m for m in methods if m["name"] == "echo")["inputSchema"]["required"] == ["text"]
        fences = [invoke("fence", "create", "--tool", "script", "--script", "plugin:" + plugin,
                         "--title", plugin + suffix)["fence"]["id"] for suffix in ("-a", "-b")]
        a, b = fences
        for fence in fences:
            until(lambda: ready(plugin, fence))
        call(plugin, str(uuid.uuid4()), "state", expect="fence_not_found")
        with concurrent.futures.ThreadPoolExecutor() as pool:
            paused = pool.submit(call, plugin, a, "hold", None, "plugin_runtime_gone")
            until(lambda: call(plugin, a, "state")["waiting"])
            invoke("settings", "set", "tools.enabled", "false")
            call(plugin, a, "state", expect="plugin_not_ready")
            invoke("settings", "set", "tools.enabled", "true")
            paused.result()
        for fence in fences:
            until(lambda: ready(plugin, fence))
        text = '第一行\r\n# Markdown\n"quotes" and `code`'
        ps = "$OutputEncoding = [Text.UTF8Encoding]::new($false); " \
             "@{ text = $env:PF_TEST_TEXT } | ConvertTo-Json -Compress | " \
             "& $env:PF_TEST_CLI --ascii plugin call $env:PF_TEST_PLUGIN echo --fence $env:PF_TEST_FENCE --stdin; exit $LASTEXITCODE"
        result = subprocess.run(["powershell.exe", "-NoProfile", "-Command", ps], capture_output=True,
                                env=dict(env, PF_TEST_TEXT=text, PF_TEST_CLI=str(cli),
                                         PF_TEST_PLUGIN=plugin, PF_TEST_FENCE=a), timeout=20)
        assert result.returncode == 0 and json.loads(result.stdout) == text, (result.stdout, result.stderr)
        call(plugin, b, "echo", {}, "validation_failed")
        call(plugin, b, "echo", {"text": "unchanged", "id": [9007199254740993]}, "validation_failed")
        call(plugin, b, "invalid", expect="validation_failed")
        for method in ("nonFinite", "noResult", "deepResult"):
            call(plugin, b, method, expect="validation_failed")
        assert call(plugin, b, "serializeOnce") == "1"
        assert call(plugin, b, "opaqueError", expect="plugin_error")["details"]["pluginCode"] == "handler_error"
        assert call(plugin, b, "empty") is None
        call(plugin, b, "notPublic", expect="plugin_method_not_found")
        call(plugin, b, "missing", expect="plugin_not_ready")
        call("method-web" if layer == "light" else "method-light", b, "echo", {"text":"wrong"}, "plugin_fence_mismatch")
        assert call(plugin, b, "conflict", expect="plugin_error")["details"]["pluginCode"] == "draft_conflict"
        assert "click" in call(plugin, b, "gesture")
        assert call(plugin, a, "state")["calls"] == 1 and call(plugin, b, "state")["calls"] == 0
        with concurrent.futures.ThreadPoolExecutor() as pool:
            held = pool.submit(call, plugin, a, "hold")
            until(lambda: call(plugin, a, "state")["waiting"])
            assert invoke("status") and not held.done()
            assert call(plugin, a, "release") == "second" and held.result() == "first"
            err = invoke("--timeout", "300", "plugin", "call", plugin, "hold", "--fence", a,
                         "--json", "{}", expect="timeout")
            assert err["details"]["outcome"] == "unknown"
            assert call(plugin, a, "release") == "second"
            # Closing just the CLI leaves the fence running. Its late reply belongs to no new call.
            with subprocess.Popen([cli, "--instance", env["PECOFENCE_INSTANCE"], "--timeout", "30000",
                                   "plugin", "call", plugin, "hold", "--fence", a, "--json", "{}"],
                                  env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as caller:
                try:
                    until(lambda: call(plugin, a, "state")["waiting"])
                finally:
                    caller.kill()
                    caller.communicate(timeout=5)
            assert call(plugin, a, "release") == "second"
            assert call(plugin, b, "state")["calls"] == 0
            if layer == "web":
                old = pool.submit(call, plugin, a, "hold", None, "plugin_runtime_gone")
                until(lambda: call(plugin, a, "state")["waiting"])
                call(plugin, a, "reload", expect="plugin_runtime_gone")
                old.result()
                until(lambda: ready(plugin, a))
            closing = pool.submit(call, plugin, a, "hold", None, "plugin_runtime_gone")
            until(lambda: call(plugin, a, "state")["waiting"])
            invoke("fence", "delete", a)
            closing.result()
        assert call(plugin, b, "state")["calls"] == 0
        invoke("fence", "delete", b)
        print(f"{layer}: discovery, isolation, UTF-8 stdin, permissions, errors, reversed replies, timeout, and closure passed", flush=True)


def stop_test_instance(process):
    if process.poll() is not None:
        raise AssertionError(f"test instance exited early with code {process.returncode}")
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    find = user32.FindWindowExW
    find.argtypes = [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]
    find.restype = wintypes.HWND
    owner = user32.GetWindowThreadProcessId
    owner.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    hwnd = None
    while hwnd := find(None, hwnd, "PecoFence.Control", None):
        pid = wintypes.DWORD()
        thread = owner(hwnd, ctypes.byref(pid))
        if pid.value == process.pid:
            user32.PostThreadMessageW(thread, 0x0012, 0, 0)  # WM_QUIT, as with --exit-after
            break
    try:
        code = process.wait(timeout=10)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
        raise
    assert code == 0, f"test instance exited with code {code}"


def main(bin_dir):
    with tempfile.TemporaryDirectory(prefix="pecofence-methods-", ignore_cleanup_errors=True) as temp:
        root = Path(temp)
        place_plugins(root)
        app = root / "pecofence.exe"
        shutil.copyfile(bin_dir / app.name, app)
        loader = Path(__file__).resolve().parents[2] / "third_party" / "webview2" / "WebView2Loader.x64.dll"
        shutil.copyfile(loader, root / "WebView2Loader.dll")
        env = dict(os.environ, PECOFENCE_INSTANCE="methods-" + uuid.uuid4().hex[:12],
                   PECOFENCE_PLUGINS_URL="http://127.0.0.1:1", PECOFENCE_TEST_UPDATE_MS="3600000",
                   PECOFENCE_UPDATE_URL="http://127.0.0.1:1", PECOFENCE_UPDATE_SITE_URL="http://127.0.0.1:1",
                   LOCALAPPDATA=str(root / "local"))
        # Normal timed shutdown also releases WebView2. Only this temporary portable copy runs.
        app_process = subprocess.Popen([app, "--portable", "--no-hide-icons", "--exit-after", "300000"],
                                       env=env, cwd=root)
        try:
            exercise(bin_dir / "pecofence-cli.exe", env)
        finally:
            stop_test_instance(app_process)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
