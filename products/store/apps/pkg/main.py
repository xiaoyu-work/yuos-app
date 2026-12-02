"""pkg — Declarative capability management for Yu OS.

Say what you need, not how to install it. Catalog queries read apt directly;
install, remove and upgrade go through PackageKit (`pkcon`), which polkit
authorizes for the active session user.
"""

import re
import shutil
import subprocess

from yuos_sdk import policy  # noqa: E402


DEFAULT_SEARCH_LIMIT = 25
MAX_SEARCH_LIMIT = 100
PACKAGE_NAME_RE = re.compile(
    r"^[a-z0-9][a-z0-9+.-]*(?::[a-z0-9][a-z0-9-]*)?$"
)


def _valid_package_name(package):
    return (
        isinstance(package, str)
        and len(package) <= 255
        and PACKAGE_NAME_RE.fullmatch(package) is not None
    )


def _run(argv):
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _pkcon(*arguments):
    output = _run(["pkcon", "--noninteractive", "--plain", *arguments])
    return {"action": arguments[0], "output": output.strip()}


def _installed_versions():
    output = _run([
        "dpkg-query", "-W", "-f", "${Package}\t${Version}\t${db:Status-Abbrev}\n",
    ])
    versions = {}
    for line in output.splitlines():
        name, version, status = line.split("\t")
        if status.startswith("ii"):
            versions[name] = version
    return versions


def _parse_control(text):
    fields = {}
    key = None
    for line in text.splitlines():
        if not line:
            break
        if line[0] in " \t" and key:
            fields[key] += "\n" + line.strip()
        elif ":" in line:
            key, value = line.split(":", 1)
            fields[key] = value.strip()
    return fields


def cmd_need(args):
    """Ensure packages are installed, only installing what's missing."""
    if not args:
        return {"error": "need requires at least one package name"}
    for pkg in args:
        if not _valid_package_name(pkg):
            return {"error": f"invalid Debian package name: {pkg!r}"}
        policy.require("sys.package", name=pkg)

    installed = _installed_versions()
    present = [pkg for pkg in args if pkg.split(":")[0] in installed]
    missing = [pkg for pkg in args if pkg not in present]
    response = {"installed": [], "already_present": present, "failed": []}
    if missing:
        response["transaction"] = _pkcon("install", *missing)
        response["installed"] = missing
    return response


def cmd_has(args):
    """Check if a capability is available."""
    if not args:
        return {"error": "has requires a name argument"}
    name = args[0]
    policy.require("sys.observe", name=name)
    command = shutil.which(name)
    if command:
        return {"name": name, "available": True, "type": "command", "details": f"found at {command}"}
    version = _installed_versions().get(name)
    if version:
        return {"name": name, "available": True, "type": "package", "details": f"installed {version}"}
    return {"name": name, "available": False}


def _parse_search_args(args):
    """Pull out --limit and return (query, limit)."""
    from yuos_sdk.canonical_argv import parse_canonical_argv
    query_parts, options = parse_canonical_argv(
        args,
        value_flags={"limit"},
    )
    limit = int(options.get("limit", DEFAULT_SEARCH_LIMIT))
    if limit <= 0:
        raise ValueError("--limit must be positive")
    if limit > MAX_SEARCH_LIMIT:
        limit = MAX_SEARCH_LIMIT
    return " ".join(query_parts).strip(), limit


def cmd_search(args):
    """Search the apt catalog for packages whose name or description
    matches the query. Read-only browse over the catalog the system
    already has indexed — use this when the user asks "what can I
    install to do X?" Pair with `show` for details and `need` to
    install.
    """
    if not args:
        return {"error": "search requires a query"}
    try:
        query, limit = _parse_search_args(args)
    except ValueError as exc:
        return {"error": str(exc)}
    if not query:
        return {"error": "search requires a query"}
    policy.require("sys.observe", name="packages")

    lines = _run(["apt-cache", "search", "--", *query.split()]).splitlines()
    results = []
    for line in lines[:limit]:
        name, _, summary = line.partition(" - ")
        results.append({"name": name, "summary": summary})
    return {
        "query": query,
        "count": len(results),
        "results": results,
        "truncated": len(lines) > limit,
    }


def cmd_show(args):
    """Show detailed metadata for a single package from the apt
    catalog: version, summary, full description, homepage,
    section, size, depends. Use after `search` to vet a candidate
    before `need`.
    """
    if not args:
        return {"error": "show requires a package name"}
    name = args[0]
    if not _valid_package_name(name):
        return {"name": name, "found": False, "error": "invalid Debian package name"}
    policy.require("sys.observe", name=name)

    fields = _parse_control(_run(["apt-cache", "show", "--no-all-versions", name]))
    summary, _, description = fields.get("Description", "").partition("\n")
    return {
        "name": name,
        "found": True,
        "version": fields.get("Version"),
        "section": fields.get("Section"),
        "homepage": fields.get("Homepage"),
        "installed_size": fields.get("Installed-Size"),
        "depends": fields.get("Depends"),
        "summary": summary,
        "description": description,
        "installed_version": _installed_versions().get(name),
    }


def cmd_list(args):
    """List installed packages from the dpkg database."""
    policy.require("sys.observe", name="packages")
    versions = _installed_versions()
    return {"packages": sorted(versions), "versions": versions}


def _single_package_action(command, args):
    if len(args) != 1 or not _valid_package_name(args[0]):
        return {"error": f"{command} requires one valid Debian package name"}
    package = args[0]
    policy.require("sys.package", name=package)
    if command == "remove":
        return _pkcon("remove", package)
    if command == "upgrade":
        return _pkcon("update", package)
    # PackageKit has no purge or hold transaction; these use apt itself.
    if command == "purge":
        argv = ["pkexec", "apt-get", "purge", "-y", "--", package]
    else:
        argv = ["pkexec", "apt-mark", command, "--", package]
    return {"action": command, "output": _run(argv).strip()}


def cmd_install_version(args):
    if len(args) != 2 or not _valid_package_name(args[0]):
        return {"error": "install-version requires <package> <version>"}
    package, version = args
    policy.require("sys.package", name=package)
    fields = _parse_control(_run(["apt-cache", "show", f"{package}={version}"]))
    return _pkcon("install", f"{package};{version};{fields['Architecture']};")


def cmd_update(args):
    if args:
        return {"error": "update takes no arguments"}
    policy.require("sys.package", wild=True)
    return _pkcon("refresh")


def cmd_upgrade_all(args):
    if args:
        return {"error": "upgrade-all takes no arguments"}
    policy.require("sys.package", wild=True)
    return _pkcon("update")


def run(command, args):
    """Entry point called by the yu router."""
    if command != "search":
        from yuos_sdk.canonical_argv import parse_canonical_argv
        try:
            args, _ = parse_canonical_argv(args)
        except ValueError as error:
            return {"error": str(error)}
    commands = {
        "need": cmd_need,
        "has": cmd_has,
        "list": cmd_list,
        "search": cmd_search,
        "show": cmd_show,
        "remove": lambda values: _single_package_action("remove", values),
        "purge": lambda values: _single_package_action("purge", values),
        "upgrade": lambda values: _single_package_action("upgrade", values),
        "hold": lambda values: _single_package_action("hold", values),
        "unhold": lambda values: _single_package_action("unhold", values),
        "install-version": cmd_install_version,
        "update": cmd_update,
        "upgrade-all": cmd_upgrade_all,
    }
    handler = commands.get(command)
    if handler is None:
        return {"error": f"unknown command: {command}"}
    try:
        return handler(args)
    except policy.PermissionDenied as denied:
        return {"error": str(denied), "denial": denied.denial}
    except policy.PolicyUnavailable as exc:
        return {"error": f"capability check failed: {exc}"}
    except RuntimeError as exc:
        return {"error": str(exc)}

from yuos_sdk.app import command as _sdk_command  # noqa: E402
_sdk_command("need")(lambda args, _op="need": run(_op, args))
_sdk_command("has")(lambda args, _op="has": run(_op, args))
_sdk_command("list")(lambda args, _op="list": run(_op, args))
_sdk_command("search")(lambda args, _op="search": run(_op, args))
_sdk_command("show")(lambda args, _op="show": run(_op, args))
_sdk_command("remove")(lambda args, _op="remove": run(_op, args))
_sdk_command("purge")(lambda args, _op="purge": run(_op, args))
_sdk_command("upgrade")(lambda args, _op="upgrade": run(_op, args))
_sdk_command("install-version")(lambda args, _op="install-version": run(_op, args))
_sdk_command("hold")(lambda args, _op="hold": run(_op, args))
_sdk_command("unhold")(lambda args, _op="unhold": run(_op, args))
_sdk_command("update")(lambda args, _op="update": run(_op, args))
_sdk_command("upgrade-all")(lambda args, _op="upgrade-all": run(_op, args))

from yuos_sdk.app import desktop as _sdk_desktop  # noqa: E402


@_sdk_desktop
def _open_desktop_gui():
    result = subprocess.run(
        ["gio", "launch", "/usr/share/applications/com.yuos.Store.desktop"],
        capture_output=True, text=True, check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return {"launched": True, "app_id": "com.yuos.Store"}