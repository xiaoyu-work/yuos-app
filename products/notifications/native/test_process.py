"""Installed native Notifications MCP against a private session bus notification server."""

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
        assert selector.select(timeout), "Notifications fixture timed out"
        value = process.stdout.readline()
        assert value, process.stderr.read()
        return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "build/native-target/debug/yuos-notifications")
    parser.add_argument("--source", type=Path, default=ROOT / "build/notifications-native")
    parser.add_argument("--fixture-binary", type=Path, default=ROOT / "build/native-target/debug/examples/notification-presentation-fixture")
    parser.add_argument("--fixture-root", type=Path, default=ROOT / "build/nf-process")
    options = parser.parse_args()
    fixture = options.fixture_root.resolve()
    if fixture == ROOT / "build" or not fixture.is_relative_to(ROOT / "build"):
        parser.error("The private fixture root must be an explicit directory under build/")
    fixture.mkdir()
    processes = []
    try:
        installed = fixture / "installed"
        stage("notifications", installed, ["yuos-notifications"])
        native = options.source.resolve()
        installation = subprocess.run([
            "just", "--justfile", str(native / "justfile"), f"rootdir={installed}",
            f"bin-src={options.binary.resolve()}", "prefix=/usr", "install",
        ], capture_output=True, text=True)
        assert installation.returncode == 0, installation.stderr
        binary = installed / "usr/bin/yuos-notifications"
        manifest = installed / "usr/lib/yuos/apps/yuos-notifications/app.json"
        assert binary.stat().st_mode & 0o777 == 0o755
        assert binary.read_bytes() == options.binary.read_bytes()
        assert manifest.read_bytes() == (ROOT / "products/notifications/apps/yuos-notifications/app.json").read_bytes()
        assert {str(path.relative_to(installed)) for path in installed.rglob("*") if path.is_file()} == {
            "usr/bin/yuos-notifications", "usr/lib/yuos/apps/yuos-notifications/app.json",
            "usr/lib/yuos/apps/yuos-notifications/web-ui.json",
            "usr/lib/yuos/apps/yuos-notifications/web/index.html",
            "usr/lib/yuos/apps/yuos-notifications/web/app.js",
            "usr/lib/yuos/apps/yuos-notifications/web/shared/client.js",
            "usr/lib/yuos/apps/yuos-notifications/web/shared/ui.js",
            "usr/lib/yuos/apps/yuos-notifications/web/shared/ui.css",
        }

        address = f"unix:path={fixture}/bus"
        bus = subprocess.Popen([
            "dbus-daemon", "--session", "--nofork", "--nopidfile", "--nosyslog",
            f"--address={address}", "--print-address=1",
        ], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        processes.append(bus)
        assert line(bus).startswith(address)
        env = {**os.environ, "DBUS_SESSION_BUS_ADDRESS": address, "HOME": str(fixture),
               "TMPDIR": str(fixture), "DISPLAY": "", "WAYLAND_DISPLAY": ""}
        daemon = subprocess.Popen([str(options.fixture_binary.resolve())], env=env, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        processes.append(daemon)
        assert line(daemon).strip() == "ready"
        broker = fixture / "yu"
        broker.write_text(
            "#!/usr/bin/python3\n"
            "import json,pathlib,sys\n"
            "args=sys.argv[1:];assert args[1:5]==['__policy','check','ui.notify','--wild']\n"
            f"allowed=(pathlib.Path({str(fixture)!r})/'granted').exists()\n"
            "print(json.dumps({'ok':True,'wire_version':1,'data':{'decision':'allow' if allowed else 'deny','verb':args[3]}}))\n"
        )
        broker.chmod(0o755)
        (fixture / "granted").touch()
        mcp_env = {**env, "YUOS_MCP_SERVER": "1", "YUOS_APP_ID": "yuos-notifications",
                   "YUOS_KERNEL_BIN": str(broker), "YUOS_APP_MANIFEST": str(manifest)}
        process = subprocess.Popen([str(binary)], env=mcp_env, stdin=subprocess.PIPE,
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        processes.append(process)
        counter = 0

        def request(method, params):
            nonlocal counter
            counter += 1
            process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": counter, "method": method, "params": params}) + "\n")
            process.stdin.flush()
            value = json.loads(line(process))
            assert value["id"] == counter, value
            return value

        def call(name, arguments, **context):
            return request("tools/call", {"name": name, "arguments": arguments, "_meta": {"yuos.dev/call-context": {
                "wire_version": 1, "call_id": f"fixture-{counter}", "trace_id": "fixture",
                "session_id": "fixture-session", "task_id": "fixture-task",
                "caller": {"kind": "system-agent", "id": "fixture", "owner_uid": 23456}, **context,
            }}})

        def success(value):
            assert "error" not in value and not value["result"].get("isError"), value
            return json.loads(value["result"]["content"][0]["text"])

        def denied(value):
            assert "error" in value or value["result"].get("isError"), value

        request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                               "clientInfo": {"name": "notification-fixture", "version": "1"}})
        process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        process.stdin.flush()
        tools = request("tools/list", {})["result"]["tools"]
        assert {tool["name"] for tool in tools} == {"notify.post", "notify.close"}
        discovery = "".join(json.dumps(message) + "\n" for message in [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2024-11-05", "capabilities": {},
                "clientInfo": {"name": "notification-argv-fixture", "version": "1"},
            }},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
        ])
        for gui in ("0", "1"):
            for arguments in [
                [], ["--gui"], ["--gui", "--help"], ["--gui", "--version"],
                ["--gui", "--gui"], ["--gui", "--", "--gui"],
                ["--gui", "file:///private-not-opened", "--unknown", "value with spaces"],
                ["--gui", os.fsdecode(b"private-not-opened-\xff")],
            ]:
                probe = subprocess.run([str(binary), *arguments], env={**mcp_env, "YUOS_APP_GUI": gui},
                                       input=discovery, capture_output=True, text=True, timeout=15)
                assert probe.returncode == 0, (gui, arguments, probe.stderr)
                messages = [json.loads(value) for value in probe.stdout.splitlines()]
                listed = [value for value in messages if value.get("id") == 2]
                assert len(listed) == 1 and listed[0]["result"]["tools"] == tools
        wrong = json.loads(manifest.read_text())
        wrong["id"] = "wrong-identity"
        (fixture / "wrong.json").write_text(json.dumps(wrong))
        refused = subprocess.run([str(binary), "--gui", "--help"],
                                 env={**mcp_env, "YUOS_APP_MANIFEST": str(fixture / "wrong.json"), "YUOS_APP_GUI": "1"},
                                 input="", capture_output=True, text=True, timeout=10)
        assert refused.returncode != 0 and "yuos-notifications" in refused.stderr
        denied(request("tools/call", {"name": "notify.post", "arguments": {"summary": "No context"}}))
        denied(call("notify.post", {}))
        denied(call("notify.post", {"summary": "Expired"}, deadline_unix_ms=1))
        for identifier in [42, "notif-x", "../private"]:
            denied(call("notify.close", {"id": identifier}))
        posted = success(call("notify.post", {"summary": "Default"}))
        rendered = json.loads(line(daemon))["rendered"]
        assert rendered["summary"] == "Default" and rendered["app_name"] == "Yu OS Agent"
        assert posted == {"id": str(rendered["id"])}
        assert success(call("notify.close", {"id": posted["id"]})) == {"closed": True}
        assert json.loads(line(daemon)) == {"closed": rendered["id"]}
        (fixture / "granted").unlink()
        denied(call("notify.post", {"summary": "Denied"}))
        print("Notifications installed payload, argv/MCP precedence and session-bus Notify/CloseNotification passed")
    finally:
        for process in reversed(processes):
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)
        shutil.rmtree(fixture)


if __name__ == "__main__":
    main()
