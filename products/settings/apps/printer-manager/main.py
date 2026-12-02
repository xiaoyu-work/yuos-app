"""printer-manager — CUPS discovery, queue, print, and cancel."""

import os
import subprocess

from yuos_sdk import policy


def _run(*argv: str) -> str:
    # CUPS command output is localized; parse the C-locale form.
    result = subprocess.run(
        argv,
        capture_output=True,
        text=True,
        check=False,
        env={**os.environ, "LC_ALL": "C"},
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def status() -> dict:
    policy.require("sys.observe", name="printing")
    printers = [
        {"name": line.split()[1], "state": line.split(None, 2)[2].strip()}
        for line in _run("lpstat", "-p").splitlines()
        if line.startswith("printer ")
    ]
    default = _run("lpstat", "-d").strip()
    return {
        "printers": printers,
        "default": default.split(": ", 1)[1] if ": " in default else None,
    }


def capabilities(printer: str) -> dict:
    policy.require("sys.observe", name="printing")
    options = {}
    for line in _run("lpoptions", "-p", printer, "-l").splitlines():
        key, _, values = line.partition(":")
        name, _, label = key.partition("/")
        choices = values.split()
        options[name] = {
            "label": label,
            "choices": [choice.lstrip("*") for choice in choices],
            "default": next(
                (choice[1:] for choice in choices if choice.startswith("*")), None
            ),
        }
    return {"printer": printer, "options": options}


def jobs(printer: str | None = None) -> dict:
    policy.require("device.printer", name="observe")
    argv = ["lpstat", "-o"] + ([printer] if printer is not None else [])
    entries = []
    for line in _run(*argv).splitlines():
        fields = line.split(None, 3)
        if len(fields) == 4:
            entries.append(
                {
                    "job_id": fields[0],
                    "user": fields[1],
                    "size": int(fields[2]),
                    "submitted": fields[3].strip(),
                }
            )
    return {"jobs": entries}


def print_document(
    printer: str,
    source: str,
    sides: str | None = None,
    copies: int = 1,
    title: str | None = None,
    media: str | None = None,
) -> dict:
    policy.require("device.printer", name="print")
    policy.require("fs.read", path=source)
    argv = ["lp", "-d", printer, "-n", str(copies)]
    if title is not None:
        argv.extend(["-t", title])
    if sides is not None:
        argv.extend(["-o", f"sides={sides}"])
    if media is not None:
        argv.extend(["-o", f"media={media}"])
    # lp prints "request id is <printer>-<n> (1 file(s))".
    output = _run(*argv, "--", source)
    return {"printer": printer, "job_id": output.split()[3], "source": source}


def cancel(job_id: str, confirm: bool) -> dict:
    policy.require("device.printer", name="control")
    _run("cancel", job_id)
    return {"job_id": job_id, "cancelled": True}
