"""firewall-manager — firewalld rich rules over firewalld's D-Bus API (firewall-cmd)."""

import ipaddress
import json
import subprocess
import uuid

from yuos_sdk import policy  # noqa: E402
from yuos_sdk.app import data_dir  # noqa: E402


OUTPUT_POLICY = "yuos-output"


def _firewall_cmd(*arguments: str) -> str:
    result = subprocess.run(
        ["firewall-cmd", *arguments], capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout.strip()


def _scope_flag(scope: str) -> str:
    kind, name = scope.split(":", 1)
    return f"--{kind}={name}"


def _rules() -> list[str]:
    rules = []
    for zone in _firewall_cmd("--permanent", "--get-zones").split():
        listed = _firewall_cmd("--permanent", f"--zone={zone}", "--list-rich-rules")
        rules += [f"zone:{zone}|{rule}" for rule in listed.splitlines()]
    if OUTPUT_POLICY in _firewall_cmd("--permanent", "--get-policies").split():
        listed = _firewall_cmd("--permanent", f"--policy={OUTPUT_POLICY}", "--list-rich-rules")
        rules += [f"policy:{OUTPUT_POLICY}|{rule}" for rule in listed.splitlines()]
    return rules


def _change(operation: str, rule_ids: list[str]) -> None:
    for rule_id in rule_ids:
        scope, rule = rule_id.split("|", 1)
        _firewall_cmd("--permanent", _scope_flag(scope), f"--{operation}-rich-rule={rule}")
    _firewall_cmd("--reload")


def _ensure_output_policy() -> None:
    if OUTPUT_POLICY in _firewall_cmd("--permanent", "--get-policies").split():
        return
    _firewall_cmd("--permanent", f"--new-policy={OUTPUT_POLICY}")
    _firewall_cmd("--permanent", f"--policy={OUTPUT_POLICY}", "--add-ingress-zone=HOST")
    _firewall_cmd("--permanent", f"--policy={OUTPUT_POLICY}", "--add-egress-zone=ANY")


def _require_confirmation(action: str, confirm: object) -> None:
    if confirm is not True:
        raise ValueError(f"{action} requires confirm=true")


def status() -> dict:
    policy.require("sys.observe", name="firewall")
    return {
        "state": _firewall_cmd("--state"),
        "default_zone": _firewall_cmd("--get-default-zone"),
        "active_zones": _firewall_cmd("--get-active-zones"),
        "rules": _rules(),
    }


def add(
    action: str,
    direction: str,
    protocol: str,
    port: int,
    remote: str | None = None,
    interface: str | None = None,
) -> dict:
    policy.require("net.firewall", name="manage")
    if direction == "output":
        if interface is not None:
            raise ValueError("firewalld binds interfaces to zones; interface applies to input rules only")
        _ensure_output_policy()
        scope = f"policy:{OUTPUT_POLICY}"
    else:
        zone = (
            _firewall_cmd(f"--get-zone-of-interface={interface}")
            if interface is not None else _firewall_cmd("--get-default-zone")
        )
        scope = f"zone:{zone}"
    rule = "rule"
    if remote is not None:
        network = ipaddress.ip_network(remote, strict=False)
        side = "source" if direction == "input" else "destination"
        rule += f' family="ipv{network.version}" {side} address="{network}"'
    rule += f' port port="{port}" protocol="{protocol}" {"accept" if action == "allow" else "reject"}'
    rule_id = f"{scope}|{rule}"
    _change("add", [rule_id])
    return {"rule_id": rule_id, "added": True}


def delete(rule_id: str) -> dict:
    policy.require("net.firewall", name="manage")
    _change("remove", [rule_id])
    return {"rule_id": rule_id, "removed": True}


def clear(confirm: bool) -> dict:
    _require_confirmation("clear", confirm)
    policy.require("net.firewall", name="manage")
    rules = _rules()
    token = uuid.uuid4().hex
    (data_dir() / f"firewall-{token}.json").write_text(json.dumps(rules), encoding="utf-8")
    _change("remove", rules)
    return {"removed": rules, "backup_token": token}


def restore(backup_token: str, confirm: bool) -> dict:
    _require_confirmation("restore", confirm)
    policy.require("net.firewall", name="manage")
    rules = json.loads((data_dir() / f"firewall-{backup_token}.json").read_text(encoding="utf-8"))
    _change("add", rules)
    return {"restored": rules, "backup_token": backup_token}