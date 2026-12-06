"""Read-only APT/dpkg catalog queries embedded into yuos-store."""

import re
import subprocess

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


def _parse_search_args(args):
    from yuos_sdk.canonical_argv import parse_canonical_argv
    query_parts, options = parse_canonical_argv(args, value_flags={"limit"})
    limit = int(options.get("limit", DEFAULT_SEARCH_LIMIT))
    if limit <= 0:
        raise ValueError("--limit must be positive")
    if limit > MAX_SEARCH_LIMIT:
        limit = MAX_SEARCH_LIMIT
    return " ".join(query_parts).strip(), limit


def cmd_search(args):
    if not args:
        return {"error": "search requires a query"}
    try:
        query, limit = _parse_search_args(args)
    except ValueError as exc:
        return {"error": str(exc)}
    if not query:
        return {"error": "search requires a query"}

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
    if not args:
        return {"error": "show requires a package name"}
    name = args[0]
    if not _valid_package_name(name):
        return {"name": name, "found": False, "error": "invalid Debian package name"}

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
    versions = _installed_versions()
    return {"packages": sorted(versions), "versions": versions}
