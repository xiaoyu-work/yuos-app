"""container-manager — Docker, Podman, and containerd inspection/control via their CLIs.

`podman` runs rootless as the user; `docker` uses the user's Docker socket
access; containerd uses `nerdctl`. Rootful Podman needs root and runs through
`pkexec podman` (polkit org.freedesktop.policykit.exec).
"""

import json
import shutil
import subprocess

from yuos_sdk import policy  # noqa: E402


def _command(runtime: str, namespace: str | None) -> list[str]:
    return {
        "docker": ["docker"],
        "podman": ["podman"],
        "podman-root": ["pkexec", "podman"],
        "containerd": ["nerdctl", "--namespace", namespace or "default"],
    }[runtime]


def _run(runtime: str, namespace: str | None, *arguments: str) -> str:
    result = subprocess.run(
        [*_command(runtime, namespace), *arguments], capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _json_lines(output: str) -> list:
    return [json.loads(line) for line in output.splitlines() if line]


def status() -> dict:
    policy.require("sys.container", name="observe")
    return {
        "runtimes": {
            "docker": shutil.which("docker"),
            "podman": shutil.which("podman"),
            "nerdctl": shutil.which("nerdctl"),
        }
    }


def list_containers(runtime: str, namespace: str | None = None) -> dict:
    policy.require("sys.container", name="observe")
    output = _run(runtime, namespace, "ps", "--all", "--no-trunc", "--format", "{{json .}}")
    return {"runtime": runtime, "containers": _json_lines(output)}


def inspect(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    policy.require("sys.container", name="observe")
    return {"runtime": runtime, "inspect": json.loads(_run(runtime, namespace, "inspect", "--", target))}


def logs(
    runtime: str,
    target: str,
    lines: int = 100,
    namespace: str | None = None,
) -> dict:
    policy.require("sys.container", name="observe")
    output = _run(runtime, namespace, "logs", "--tail", str(lines), "--", target)
    return {"runtime": runtime, "target": target, "logs": output}


def processes(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    policy.require("sys.container", name="observe")
    return {"runtime": runtime, "target": target, "processes": _run(runtime, namespace, "top", target)}


def stats(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    policy.require("sys.container", name="observe")
    output = _run(runtime, namespace, "stats", "--no-stream", "--format", "{{json .}}", target)
    return {"runtime": runtime, "target": target, "stats": _json_lines(output)}


def namespaces(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    policy.require("sys.container", name="observe")
    pid = _run(runtime, namespace, "inspect", "--format", "{{.State.Pid}}", "--", target).strip()
    output = subprocess.run(
        ["lsns", "--json", "--task", pid], capture_output=True, text=True, check=False
    )
    if output.returncode != 0:
        raise RuntimeError(output.stderr.strip() or output.stdout.strip())
    return {"runtime": runtime, "target": target, "pid": int(pid), **json.loads(output.stdout)}


def _control_container(
    action: str,
    runtime: str,
    target: str,
    namespace: str | None,
    *options: str,
) -> dict:
    policy.require("sys.container", name="control")
    output = _run(runtime, namespace, action, *options, "--", target)
    return {"runtime": runtime, "target": target, "action": action, "output": output.strip()}


def start(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    return _control_container("start", runtime, target, namespace)


def stop(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    return _control_container("stop", runtime, target, namespace)


def restart(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    return _control_container("restart", runtime, target, namespace)


def pause(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    return _control_container("pause", runtime, target, namespace)


def unpause(
    runtime: str,
    target: str,
    namespace: str | None = None,
) -> dict:
    return _control_container("unpause", runtime, target, namespace)


def kill(
    runtime: str,
    target: str,
    signal: str,
    namespace: str | None = None,
) -> dict:
    return _control_container("kill", runtime, target, namespace, "--signal", signal)


def remove(
    runtime: str,
    target: str,
    namespace: str | None = None,
    *,
    confirm: bool,
) -> dict:
    if confirm is not True:
        raise ValueError("remove requires confirm=true")
    return _control_container("rm", runtime, target, namespace)