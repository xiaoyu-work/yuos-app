"""Installed Player and its MCP tools against a private session bus and MPRIS fixture."""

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

ACTIONS = {"play", "pause", "stop", "next", "previous", "toggle", "status"}
PERMISSIONS = ("desktop.media.observe", "desktop.media.control")


def line(process, timeout=15):
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ)
        assert selector.select(timeout), "Media Player fixture timed out"
        value = process.stdout.readline()
        assert value, process.stderr.read()
        return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "build/native-target/debug/yuos-player")
    parser.add_argument("--source", type=Path, default=ROOT / "build/media-player-native")
    parser.add_argument("--fixture-binary", type=Path, default=ROOT / "build/native-target/debug/examples/media-player-mpris-fixture")
    options = parser.parse_args()
    fixture = ROOT / "build/player-process-fixture"
    fixture.mkdir()
    processes = []
    try:
        installed = fixture / "installed"
        stage("media-player", installed)
        native = options.source.resolve()
        fixture_binary = options.fixture_binary.resolve()
        installation = subprocess.run([
            "just", "--justfile", str(native / "justfile"), f"rootdir={installed}",
            f"bin-src={options.binary.resolve()}", "prefix=/usr", "install",
        ], capture_output=True, text=True)
        assert installation.returncode == 0, installation.stderr
        binary = installed / "usr/bin/yuos-player"
        assert binary.stat().st_mode & 0o777 == 0o755
        for source, target in [
            ("target/xdgen/com.yuos.Player.desktop", "applications/com.yuos.Player.desktop"),
            ("target/xdgen/com.yuos.Player.metainfo.xml", "metainfo/com.yuos.Player.metainfo.xml"),
            ("res/com.yuos.Player.thumbnailer", "thumbnailers/com.yuos.Player.thumbnailer"),
            ("res/icons/hicolor/scalable/apps/com.yuos.Player.svg", "icons/hicolor/scalable/apps/com.yuos.Player.svg"),
        ]:
            assert (installed / "usr/share" / target).read_bytes() == (native / source).read_bytes()
        desktop = (installed / "usr/share/applications/com.yuos.Player.desktop").read_text()
        assert "Exec=yuos-player" in desktop and "Name[fr]=" in desktop
        address = f"unix:path={fixture}/bus"
        bus = subprocess.Popen([
            "dbus-daemon", "--session", "--nofork", "--nopidfile", "--nosyslog",
            f"--address={address}", "--print-address=1",
        ], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        processes.append(bus)
        assert line(bus).startswith(address)
        env = {**os.environ, "DBUS_SESSION_BUS_ADDRESS": address, "TMPDIR": str(fixture),
               "HOME": str(fixture), "DISPLAY": "", "WAYLAND_DISPLAY": ""}
        other = subprocess.Popen([str(fixture_binary), "--other"], env=env,
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        processes.append(other)
        assert line(other).strip() == "other-ready"
        ui = subprocess.Popen([str(fixture_binary)], env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        processes.append(ui)
        own_name = line(ui).strip()
        assert own_name == f"org.mpris.MediaPlayer2.com.yuos.Player.pid{ui.pid}"

        broker = fixture / "yu"
        broker.write_text(
            "#!/usr/bin/python3\n"
            "import json,pathlib,sys\n"
            "args=sys.argv[1:];assert args[1:3]==['__policy','check'] and args[4:]==['--name','yuos-player']\n"
            f"allowed=(pathlib.Path({str(fixture)!r})/args[3]).exists()\n"
            "print(json.dumps({'ok':True,'wire_version':1,'data':{'decision':'allow' if allowed else 'deny','verb':args[3]}}))\n"
        )
        broker.chmod(0o755)
        for permission in PERMISSIONS:
            (fixture / permission).touch()
        mcp_env = {**env, "YUOS_MCP_SERVER": "1", "YUOS_APP_ID": "yuos-player", "YUOS_KERNEL_BIN": str(broker),
                   "YUOS_APP_MANIFEST": str(installed / "usr/lib/yuos/apps/yuos-player/app.json")}
        process = subprocess.Popen([str(binary)], env=mcp_env, stdin=subprocess.PIPE,
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        processes.append(process)
        counter = 0

        def request(method, params):
            nonlocal counter
            counter += 1
            process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": counter,
                                           "method": method, "params": params}) + "\n")
            process.stdin.flush()
            value = json.loads(line(process))
            assert value["id"] == counter, value
            return value

        def call(action, arguments=None, **context):
            return request("tools/call", {
                "name": f"player.{action}", "arguments": arguments or {},
                "_meta": {"yuos.dev/call-context": {
                    "wire_version": 1, "call_id": f"fixture-{counter}", "trace_id": "fixture",
                    "session_id": "fixture-session", "task_id": "fixture-task",
                    "caller": {"kind": "system-agent", "id": "fixture", "owner_uid": 1000}, **context,
                }},
            })

        def success(value):
            assert "error" not in value and not value["result"].get("isError"), value
            return json.loads(value["result"]["content"][0]["text"])

        def denied(value):
            assert "error" in value or value["result"].get("isError"), value

        request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                              "clientInfo": {"name": "media-fixture", "version": "1"}})
        process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        process.stdin.flush()
        tools = request("tools/list", {})["result"]["tools"]
        assert {tool["name"] for tool in tools} == {f"player.{name}" for name in ACTIONS}
        wrong = json.loads((installed / "usr/lib/yuos/apps/yuos-player/app.json").read_text())
        wrong["id"] = "wrong-identity"
        (fixture / "wrong.json").write_text(json.dumps(wrong))
        wrong_identity = subprocess.run([str(binary)], env={**mcp_env, "YUOS_APP_MANIFEST": str(fixture / "wrong.json")},
                                        input="", capture_output=True, text=True, timeout=10)
        assert wrong_identity.returncode != 0 and "yuos-player" in wrong_identity.stderr
        denied(request("tools/call", {"name": "player.status", "arguments": {}}))
        for action, arguments, context in [
            ("status", {"player": "org.mpris.MediaPlayer2.OtherFixture"}, {}),
            ("play", {"url": "file:///private"}, {}),
            ("open", {}, {}), ("status", {}, {"deadline_unix_ms": 1}),
        ]:
            denied(call(action, arguments, **context))
        status = success(call("status"))
        assert status == {
            "status": "Paused", "title": "Synthetic visible track 0", "artist": ["Synthetic artist"],
            "album": "Synthetic album", "length_micros": 30_000_000, "url": "file:///synthetic/track0.ogg",
        }
        for action, expected, title in [
            ("play", "Playing", "Synthetic visible track 0"),
            ("pause", "Paused", "Synthetic visible track 0"),
            ("toggle", "Playing", "Synthetic visible track 0"),
            ("next", "Playing", "Synthetic visible track 1"),
            ("previous", "Playing", "Synthetic visible track 0"),
            ("stop", "Stopped", "Synthetic visible track 0"),
        ]:
            assert success(call(action)) == {"ok": True}
            live = success(call("status"))
            assert live["status"] == expected and live["title"] == title, live
        ui.stdin.write("ui-title:Changed in native UI\n")
        ui.stdin.flush()
        assert line(ui).strip() == "updated"
        assert success(call("status"))["title"] == "Changed in native UI"
        for permission, action in [("desktop.media.observe", "status"), ("desktop.media.control", "play")]:
            (fixture / permission).unlink()
            denied(call(action))
            (fixture / permission).touch()
        ui.terminate()
        ui.wait(timeout=5)
        denied(call("play"))
        assert other.poll() is None, other.stderr.read()
        print("Player installed resources, seven live MCP tools with separate grants over the session-bus MPRIS interface passed")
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
