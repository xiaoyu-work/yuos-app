"""user-manager — local accounts through AccountsService, groups through shadow-utils."""

import grp
import json
import pwd
import subprocess

from yuos_sdk import policy
from yuos_sdk.credentials import load_credential


ACCOUNTS = ("org.freedesktop.Accounts", "/org/freedesktop/Accounts", "org.freedesktop.Accounts")
USER = "org.freedesktop.Accounts.User"
USER_PROPERTIES = ("UserName", "RealName", "Uid", "HomeDirectory", "Shell", "Locked", "AccountType")


def _run(*argv: str, stdin: str | None = None) -> str:
    result = subprocess.run(
        argv, input=stdin, capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _busctl(*args: str) -> list:
    """Run busctl and return the decoded data of each reply value."""
    output = _run("busctl", "--json=short", *args)
    return [json.loads(line)["data"] for line in output.splitlines() if line.strip()]


def _user_path(user: str) -> str:
    return _busctl("call", *ACCOUNTS, "FindUserByName", "s", user)[0][0]


def _set(user: str, method: str, signature: str, *values: str) -> None:
    _run("busctl", "call", ACCOUNTS[0], _user_path(user), USER, method, signature, *values)


def _manage() -> None:
    policy.require("sys.identity", name="manage")


def status() -> dict:
    policy.require("sys.observe", name="identities")
    groups = grp.getgrall()
    users = []
    for path in _busctl("call", *ACCOUNTS, "ListCachedUsers")[0][0]:
        values = _busctl("get-property", ACCOUNTS[0], path, USER, *USER_PROPERTIES)
        account = dict(zip(USER_PROPERTIES, values))
        users.append(
            {
                "user": account["UserName"],
                "full_name": account["RealName"],
                "uid": account["Uid"],
                "home": account["HomeDirectory"],
                "shell": account["Shell"],
                "locked": account["Locked"],
                "administrator": account["AccountType"] == 1,
                "groups": [
                    group.gr_name for group in groups if account["UserName"] in group.gr_mem
                ],
            }
        )
    return {
        "users": users,
        "groups": [
            {"group": group.gr_name, "gid": group.gr_gid, "members": group.gr_mem}
            for group in groups
        ],
    }


def create_user(
    user: str,
    groups: str | None = None,
    full_name: str | None = None,
    shell: str | None = None,
) -> dict:
    _manage()
    _busctl("call", *ACCOUNTS, "CreateUser", "ssi", user, full_name or "", "0")
    if shell is not None:
        _set(user, "SetShell", "s", shell)
    if groups is not None:
        _run("pkexec", "usermod", "--append", "--groups", groups, user)
    return {"user": user, "created": True}


def delete_user(user: str, confirm: bool) -> dict:
    _manage()
    uid = pwd.getpwnam(user).pw_uid
    # Keep the home directory, matching the existing delete-user contract.
    _run("busctl", "call", *ACCOUNTS, "DeleteUser", "xb", str(uid), "false")
    return {"user": user, "deleted": True}


def lock_user(user: str) -> dict:
    _manage()
    _set(user, "SetLocked", "b", "true")
    return {"user": user, "locked": True}


def unlock_user(user: str) -> dict:
    _manage()
    _set(user, "SetLocked", "b", "false")
    return {"user": user, "locked": False}


def set_shell(user: str, shell: str) -> dict:
    _manage()
    _set(user, "SetShell", "s", shell)
    return {"user": user, "shell": shell}


def set_password(user: str, credential: str) -> dict:
    _manage()
    policy.require("secret.read", name=credential)
    namespace, _, name = credential.rpartition("/")
    password, error = load_credential(name, namespace=namespace or "default")
    if error:
        raise RuntimeError(error)
    # AccountsService takes a crypt(3) hash; the plaintext only travels over stdin.
    hashed = _run("openssl", "passwd", "-6", "-stdin", stdin=password).strip()
    _set(user, "SetPassword", "ss", hashed, "")
    return {"user": user, "password_set": True}


def create_group(group: str) -> dict:
    _manage()
    _run("pkexec", "groupadd", group)
    return {"group": group, "created": True}


def delete_group(group: str, confirm: bool) -> dict:
    _manage()
    _run("pkexec", "groupdel", group)
    return {"group": group, "deleted": True}


def add_to_group(user: str, group: str) -> dict:
    _manage()
    _run("pkexec", "gpasswd", "--add", user, group)
    return {"user": user, "group": group, "member": True}


def remove_from_group(user: str, group: str) -> dict:
    _manage()
    _run("pkexec", "gpasswd", "--delete", user, group)
    return {"user": user, "group": group, "member": False}


def restore(backup_token: str, confirm: bool) -> dict:
    _manage()
    raise RuntimeError(
        "user-manager applies changes directly through AccountsService and keeps "
        "no identity backups to restore"
    )
