"""Run the installed Store binary against synthetic catalogs and an OS broker."""

import json
import os
from pathlib import Path
import selectors
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
from stage import IGNORE, stage


def main():
    fixture = ROOT / "build/store-process-fixture"
    fixture.mkdir()
    process = None
    try:
        installed = fixture / "installed"
        stage("store", installed, ["yuos-store"])
        python = installed / "usr/lib/yuos/python"
        shutil.copytree(ROOT / "yuos-sdk/python/src/yuos_sdk", python / "yuos_sdk", ignore=IGNORE)
        subprocess.run([
            "just", "--justfile", str(ROOT / "build/store-native/justfile"),
            f"rootdir={installed}", f"bin-src={ROOT / 'build/native-target/debug/yuos-store'}",
            "install",
        ], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        binary = installed / "usr/bin/yuos-store"
        assert binary.stat().st_mode & 0o777 == 0o755
        assert "Exec=yuos-store" in (installed / "usr/share/applications/com.yuos.Store.desktop").read_text()
        assert (installed / "usr/share/metainfo/com.yuos.Store.metainfo.xml").is_file()
        assert (installed / "usr/share/icons/hicolor/scalable/apps/com.yuos.Store.svg").is_file()
        assert (ROOT / "build/native-target/debug/flathub-stats").is_file()
        namespace = "/run/store-fixture"
        broker = fixture / "yu"
        broker.write_text(
            "#!/usr/bin/python3\n"
            "import json,pathlib,sys,os\n"
            f"root=pathlib.Path({namespace!r})\n"
            "args=sys.argv[1:]\n"
            "with (root/'calls').open('a') as f:f.write(json.dumps([args,os.environ.get('YUOS_SESSION')])+'\\n')\n"
            "if (root/'deny').exists():\n"
            " print(json.dumps({'wire_version':1,'ok':False,'error':{'code':'denied','message':'fixture denied'}}));sys.exit(1)\n"
            "if args[1]=='__policy':data={'decision':'allow','verb':args[3]}\n"
            "else:raise SystemExit(99)\n"
            "print(json.dumps({'wire_version':1,'ok':True,'data':data}))\n"
        )
        broker.chmod(0o755)
        command = [
            "bwrap", "--die-with-parent", "--unshare-net", "--ro-bind", "/", "/",
            "--dev", "/dev", "--tmpfs", "/run", "--tmpfs", "/usr/lib",
            "--tmpfs", "/usr/local/bin", "--tmpfs", "/usr/bin",
        ]
        for library in Path("/usr/lib").iterdir():
            if library.name != "yuos":
                command += ["--ro-bind", str(library), str(library)]
        command += [
            "--bind", str(fixture), namespace,
            "--ro-bind", str(Path("/usr/bin/python3").resolve()), "/usr/bin/python3",
            "--ro-bind", str(installed / "usr/lib/yuos"), "/usr/lib/yuos",
            "--ro-bind", str(broker), "/usr/local/bin/yu",
            "--ro-bind", str(binary), "/usr/bin/yuos-store",
        ]
        for name, value in {
            "YUOS_MCP_SERVER": "1", "YUOS_APP_MANIFEST": "/usr/lib/yuos/apps/yuos-store/app.json",
            "YUOS_SESSION": "worker-session", "YUOS_DATA_DIR": namespace + "/data",
            "HOME": namespace, "TMPDIR": namespace, "YUOS_KERNEL_BIN": "/usr/local/bin/yu",
            "YUOS_BIN": "/untrusted/must-not-execute", "OPENAI_API_KEY": "synthetic-scrub-me",
            "PATH": "/usr/bin", "DISPLAY": "", "WAYLAND_DISPLAY": "",
        }.items():
            command += ["--setenv", name, value]
        process = subprocess.Popen(
            [*command, "--", "/usr/bin/yuos-store"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        selector = selectors.DefaultSelector()
        selector.register(process.stdout, selectors.EVENT_READ)
        counter = 0

        def request(method, params):
            nonlocal counter
            counter += 1
            process.stdin.write(json.dumps({
                "jsonrpc": "2.0", "id": counter, "method": method, "params": params,
            }) + "\n")
            process.stdin.flush()
            assert selector.select(30), f"Store MCP timed out: {method}"
            line = process.stdout.readline()
            assert line, process.stderr.read()
            response = json.loads(line)
            assert response["id"] == counter
            return response

        def call(name, args, **context):
            return request("tools/call", {
                "name": "store." + name, "arguments": args,
                "_meta": {"yuos.dev/call-context": {
                    "wire_version": 1, "call_id": f"fixture-{counter}", "trace_id": "fixture",
                    "session_id": "caller-session", "task_id": "fixture-task",
                    "caller": {"kind": "system-agent", "id": "fixture", "owner_uid": 1000},
                    **context,
                }},
            })

        request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                              "clientInfo": {"name": "store-fixture", "version": "1"}})
        process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        process.stdin.flush()
        assert {tool["name"] for tool in request("tools/list", {})["result"]["tools"]} == {
            "store.search", "store.installed", "store.show", "store.open",
        }
        assert "error" in request("tools/call", {"name": "store.installed", "arguments": {}})
        assert not (fixture / "calls").exists()
        for name, args, context in [
            ("search", {"query": ""}, {}), ("search", {"query": "fixture", "limit": "2"}, {}),
            ("show", {"name": "../escape"}, {}), ("open", {"name": "-oHook=id"}, {}),
            ("installed", {}, {"deadline_unix_ms": 1}),
            ("install", {"name": "fixture-one"}, {}),
        ]:
            reply = call(name, args, **context)
            assert "error" in reply or reply["result"].get("isError"), reply
        assert not (fixture / "calls").exists()
        (fixture / "deny").touch()
        assert call("open", {})["result"]["isError"]
        calls = [json.loads(line) for line in (fixture / "calls").read_text().splitlines()]
        assert calls == [[["--wire=1", "__policy", "check", "proc.spawn", "--name", "yuos-store"], "worker-session"]]
        print("Store installed binary: four authenticated tools, argument errors, expiry and permission denial passed")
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
