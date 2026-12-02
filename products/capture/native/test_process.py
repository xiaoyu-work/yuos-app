"""Real Capture binary/resources and MCP argument/permission errors without a user bus."""

import argparse
import json
import os
from pathlib import Path
import selectors
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
from stage import stage  # noqa: E402


def line(process, timeout=15):
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ)
        assert selector.select(timeout), "Capture fixture timed out"
        result = process.stdout.readline()
        assert result, process.stderr.read()
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "build/native-target/debug/yuos-screenshot")
    parser.add_argument("--source", type=Path, default=ROOT / "build/capture-native")
    options = parser.parse_args()
    fixture = ROOT / "build/capture-process-fixture"
    fixture.mkdir()
    process = None
    try:
        installed = fixture / "installed"
        stage("capture", installed)
        native = options.source.resolve()
        installer = [
            "just", "--justfile", str(native / "justfile"), f"rootdir={installed}",
            "prefix=/usr", f"bin-src={options.binary.resolve()}", "install",
        ]
        subprocess.run(installer, check=True, capture_output=True, text=True)
        binary = installed / "usr/bin/yuos-screenshot"
        assert os.access(binary, os.X_OK)
        for resource in (native / "resources").rglob("*"):
            if resource.is_file():
                relative = resource.relative_to(native / "resources")
                target = installed / "usr/share" / (
                    Path("applications") / relative if relative.suffix == ".desktop" else relative
                )
                assert target.read_bytes() == resource.read_bytes(), target
        output = fixture / "shots"
        output.mkdir()
        broker = fixture / "yu"
        broker.write_text(
            """#!/usr/bin/python3
import json, pathlib, sys
root = pathlib.Path(__file__).parent
args = sys.argv[1:]
with (root / 'calls').open('a') as log:
    log.write(json.dumps(args) + '\\n')
assert args[0] == '--wire=1' and args[1] == '__policy'
print(json.dumps({'ok':True,'wire_version':1,'data':{'decision':'deny','verb':args[3],'reason':'fixture denied'}}))
"""
        )
        broker.chmod(0o755)
        env = {
            **os.environ,
            "DBUS_SESSION_BUS_ADDRESS": f"unix:path={fixture}/no-user-bus",
            "DISPLAY": "", "WAYLAND_DISPLAY": "", "HOME": str(fixture / "home"),
            "XDG_CONFIG_HOME": str(fixture / "config"), "XDG_DATA_HOME": str(fixture / "data"),
            "TMPDIR": str(fixture), "YUOS_MCP_SERVER": "1", "YUOS_APP_ID": "yuos-screenshot",
            "YUOS_APP_MANIFEST": str(installed / "usr/lib/yuos/apps/yuos-screenshot/app.json"),
            "YUOS_KERNEL_BIN": str(broker),
        }
        process = subprocess.Popen(
            [str(binary)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, text=True, env=env, cwd=fixture,
        )
        counter = 0

        def request(method, params):
            nonlocal counter
            counter += 1
            process.stdin.write(json.dumps({
                "jsonrpc": "2.0", "id": counter, "method": method, "params": params,
            }) + "\n")
            process.stdin.flush()
            result = json.loads(line(process))
            assert result["id"] == counter
            return result

        def call(arguments, **context):
            return request("tools/call", {
                "name": "screenshot.capture", "arguments": arguments,
                "_meta": {"yuos.dev/call-context": {
                    "wire_version": 1, "call_id": f"fixture-{counter}", "trace_id": "fixture",
                    "session_id": "fixture-session", "task_id": "fixture-task",
                    "caller": {"kind": "system-agent", "id": "fixture", "owner_uid": 1000},
                    **context,
                }},
            })

        request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                               "clientInfo": {"name": "capture-fixture", "version": "1"}})
        process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        process.stdin.flush()
        tool, = request("tools/list", {})["result"]["tools"]
        assert tool["inputSchema"]["properties"]["interactive"]["enum"] == [False]
        assert "error" in request("tools/call", {
            "name": "screenshot.capture", "arguments": {"save_dir": str(output)},
        })
        for arguments in [
            {"save_dir": str(output), "interactive": True},
            {"save_dir": str(output), "modal": "false"},
            {"save_dir": 1}, {"save_dir": ""}, {"save_dir": "relative"},
            {"save_dir": "~/Pictures"}, {"save_dir": str(output), "owner_uid": 0},
        ]:
            response = call(arguments)
            assert "error" in response or response["result"].get("isError"), response
        expired = call({"save_dir": str(output)}, deadline_unix_ms=1)
        assert "error" in expired or expired["result"].get("isError")
        assert not (fixture / "calls").exists()
        assert call({"save_dir": str(output)})["result"]["isError"]
        calls = [json.loads(value) for value in (fixture / "calls").read_text().splitlines()]
        assert calls == [["--wire=1", "__policy", "check", "desktop.capture", "--name", "screen"]]
        assert not list(output.iterdir())
        print("Capture: real installed binary/resources and MCP argument and permission errors passed. "
              "Portal capture and notifications need a real desktop session.")
    finally:
        if process is not None:
            process.terminate()
            try:
                process.communicate(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.communicate()
        shutil.rmtree(fixture)


if __name__ == "__main__":
    main()
