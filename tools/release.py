"""Plan and build selected App Debian releases without building an operating system."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

from release_common import (
    ROOT, config, control_bytes, license_files, package_record, relative_path, run, version,
    work_path, write_json,
)
import stage
import native_payload as native_apps
from release_payload import validate_install_tree
from release_development import build_archive, source_closure
from release_snapshots import read_metadata
from release_wheels import stage_wheels

WORKERS = min(4, os.cpu_count() or 4)


def selections(value):
    requested = value.split(",")
    if not value or any(item != item.strip() or not item for item in requested):
        raise ValueError("Select comma-separated product names, capability:<name>, support or sets")
    products = stage.products()
    held = {
        product for product in products
        if stage.load_package(product, "product")[1].get("release") is False
    }
    requested_held = held.intersection(requested)
    if requested_held:
        raise ValueError(f"App build is not qualified for release: {', '.join(sorted(requested_held))}")
    available = [*(product for product in products if product not in held),
                 *(f"capability:{name}" for name in stage.sources("capability")),
                 "support", "sets"]
    if requested == ["all"]:
        return sorted(available)
    if len(set(requested)) != len(requested) or any(item not in available for item in requested):
        raise ValueError("Unknown or repeated release selection")
    return sorted(requested)


def source_selection(selection):
    if selection.startswith("capability:"):
        return "capability", selection.removeprefix("capability:")
    return "product", selection


def package_name(name, kind):
    return f"yuos-{'cap' if kind == 'capability' else 'app'}-{name}"


def require_repository_sdk():
    if not (ROOT / "yuos-sdk/rust/Cargo.toml").is_file() or not (
        ROOT / "yuos-sdk/python/src/yuos_sdk/__init__.py"
    ).is_file():
        raise ValueError("Missing checked-in Yu OS SDK")


REPLACED_DESKTOP_PRODUCTS = {
    "calendar", "capture", "clipboard", "editor", "files", "launcher",
    "mail", "media-player", "notifications", "settings", "store", "terminal",
}


def packages_for(selection):
    settings = config()
    if selection == "support":
        return [{"package": "yuos-app-support", "variant": "support", "architecture": "all",
                 "selection": selection, "apps": []}]
    if selection == "sets":
        return [{"package": settings["headless_set"], "variant": "agent", "architecture": "all",
                 "selection": selection, "apps": []}]
    kind, name = source_selection(selection)
    source, package = stage.load_package(name, kind)
    if package.get("release") is False:
        raise ValueError(f"App build is not qualified for release: {selection}")
    if "native_payload" in package:
        native_apps.plan(name)
    manifests = {
        app_id: read_metadata(path / "app.json")
        for app_id, path in stage.app_entries(source, package).items()
    }
    if any(manifest["runtime"] not in ("python", "binary", "shell") for manifest in manifests.values()):
        raise ValueError("App runtime needs an explicit release partition")
    desktop = [app_id for app_id, manifest in manifests.items() if manifest["runtime"] != "python"]
    if desktop and not package.get("native"):
        raise ValueError(f"Desktop identities have no real native build: {name}")
    apps = list(manifests.keys())
    base = package_name(name, kind)
    if package.get("native"):
        return [
            {"package": base, "variant": "unified", "architecture": architecture,
             "selection": selection, "apps": apps}
            for architecture in settings["architectures"]
        ]
    return [{"package": base, "variant": "agent", "architecture": "all",
             "selection": selection, "apps": apps}]


def make_plan(selected, release_version, *, fixtures=False):
    selected = selections(selected)
    version(release_version)
    if not isinstance(fixtures, bool):
        raise ValueError("Fixture archive selection must be a boolean")
    revision = run(["git", "rev-parse", "HEAD"]).stdout.decode().strip()
    epoch = int(run(["git", "show", "-s", "--format=%ct", "HEAD"]).stdout)
    entries = [entry for selection in selected for entry in packages_for(selection)]
    jobs = [{"architecture": "all", "runner": "ubuntu-24.04",
             "toolchain": config()["rust_toolchain"]}]
    for architecture, runner in (("amd64", "ubuntu-24.04"), ("arm64", "ubuntu-24.04-arm")):
        for selection in sorted({entry["selection"] for entry in entries if entry["architecture"] == architecture}):
            jobs.append({"architecture": architecture, "selection": selection, "runner": runner,
                         "toolchain": config()["rust_toolchain"]})
    return {
        "format": "yuos.app-release-plan/v1", "version": release_version,
        "include_fixtures": fixtures,
        "source_revision": revision, "source_date_epoch": epoch,
        "selections": selected, "packages": entries, "matrix": {"include": jobs},
    }


def load_plan(path):
    plan = json.loads(path.read_text())
    expected = make_plan(",".join(plan["selections"]), plan["version"], fixtures=plan["include_fixtures"])
    if plan != expected:
        raise ValueError("Release plan differs from the selected source commit or package contract")
    return plan


def dependencies(entry, release_version):
    settings = config()
    selection = entry["selection"]
    if selection == "sets":
        other = [
            item["package"]
            for selected in selections("all") if selected not in ("support", "sets")
            for item in packages_for(selected)
        ]
        return sorted(set(["yuos-app-support", *other]))
    result = [settings["runtime_dependency"], "python3 (>= 3.11)"]
    if selection == "support":
        return [*result, "python3-idna (>= 3.3)", "python3-idna (<< 4)"]
    result.append("yuos-app-support")
    kind, name = source_selection(selection)
    source, package = stage.load_package(name, kind)
    selected = set(entry["apps"])
    # Resolve the same exports as staging, but give every library one dpkg owner.
    stage.python_libraries(source, package, entry["apps"])
    for dependency in package.get("python_dependencies", []):
        if selected.intersection(dependency["apps"]):
            result.append(package_name(dependency["name"], dependency["kind"]))
    result.extend(settings["dependencies"].get(name, []))
    result.extend(settings.get("desktop_dependencies", {}).get(name, []))
    return sorted(set(result))


SUPPORT_POSTINST = b"""#!/bin/sh
set -e
if [ "$1" = configure ] && [ -z "${DPKG_ROOT:-}" ] && [ -x /usr/local/bin/yuosd ]; then
    mkdir -p /usr/share/keyrings
    python3 -c 'import base64, pathlib; p = pathlib.Path("/usr/share/keyrings/yuos-archive-keyring.gpg"); p.write_bytes(base64.b64decode("mDMEawIYghYJKwYBBAHaRw8BAQdANRsG2D4Ly8YOq4dYJqF68aMRmycv7CwZ0KS27AVQH9W0EVl1IE9TIEFQVCBBcmNoaXZliJYEExYKAD4WIQTLUzSTE3BcO8scL4S+svH0iaKYygUCawIYggIbAwUJA8JnAAULCQgHAgYVCgkICwIEFgIDAQIeAQIXgAAKCRC+svH0iaKYyimgAQDnm1zEwE2RS1Kln767ETBPzLzNMc5I5YbDY7QKjFHyqAEA684GQHK6VottkMeSaFZpo7zzAY04n7soJt/uKAQOcgU=")); p.chmod(0o644)' || true
    if [ ! -e /etc/apt/sources.list.d/yuos.list ]; then
        mkdir -p /etc/apt/sources.list.d
        cat > /etc/apt/sources.list.d/yuos.sources <<'EOF'
Types: deb
URIs: https://xiaoyu-work.github.io/Yu-OS/apt
Suites: trixie
Components: main
Signed-By: /usr/share/keyrings/yuos-archive-keyring.gpg
Check-Valid-Until: yes
Allow-Insecure: no
Allow-Weak: no
Allow-Downgrade-To-Insecure: no
By-Hash: yes
EOF
        chmod 0644 /etc/apt/sources.list.d/yuos.sources || true
    fi
    rm -f /etc/apt/apt.conf.d/50yuos-security-floor
    if [ -f /var/lib/yuos/security/floor.json ]; then
        python3 - <<'PY' || true
import datetime, hashlib, json, os, pathlib
f = pathlib.Path("/var/lib/yuos/security/floor.json")
old = f.read_bytes()
prev = hashlib.sha256(old).hexdigest()
doc = json.loads(old)
keys = sorted(set(doc.get("trusted_keys", [])) | {
    "CB53349313705C3BCB1C2F84BEB2F1F489A298CA",
    "BEB2F1F489A298CA",
})
if keys != doc.get("trusted_keys"):
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    doc.update(
        generation=int(doc["generation"]) + 1,
        previous_sha256=prev,
        trusted_keys=keys,
        updated_at=now,
    )
    raw = (json.dumps(doc, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")
    tmp = f.parent / "floor.json.new"
    tmp.write_bytes(raw)
    tmp.chmod(0o600)
    os.replace(tmp, f)
    hist_entry = {
        "floor_sha256": hashlib.sha256(raw).hexdigest(),
        "format": "yuos.security-floor-history/v1",
        "generation": doc["generation"],
        "previous_sha256": prev,
        "reason": "trust official apt key",
        "recorded_at": now,
    }
    hist_raw = (json.dumps(hist_entry, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")
    hist = f.parent / "history.jsonl"
    with hist.open("ab") as hf:
        hf.write(hist_raw)
PY
        /usr/lib/yuos/bin/yuos-security-floor project >/dev/null 2>&1 || true
    fi
fi
exit 0
"""


def write_control(root, entry, plan, extra_dependencies=()):
    selection = entry["selection"]
    kind, name = source_selection(selection) if selection not in ("support", "sets") else (selection, selection)
    control = {
        "Package": entry["package"], "Version": plan["version"], "Section": "misc",
        "Priority": "optional", "Architecture": entry["architecture"],
        "Maintainer": "Yu OS Applications <noreply@github.com>",
        "Homepage": "https://github.com/xiaoyu-work/yuos-app",
        "Depends": ", ".join(sorted(set(dependencies(entry, plan["version"])) | set(extra_dependencies))),
        "X-YuOS-Product": name, "X-YuOS-Source-Kind": kind, "X-YuOS-Variant": entry["variant"],
        "X-YuOS-Runtime-ABI": "1", "X-YuOS-Source-Revision": plan["source_revision"],
        "Description": f"Yu OS Applications - {name} ({entry['variant']})\n"
                       " Independently updated application payload; authority remains in Yu OS.\n"
                       " Installed App identities, grants and user data remain separate.",
    }
    if kind == "product" and (entry["variant"] == "unified" or name in REPLACED_DESKTOP_PRODUCTS):
        desktop_pkg = f"{entry['package']}-desktop"
        control["Replaces"] = desktop_pkg
        control["Breaks"] = desktop_pkg
        control["Provides"] = desktop_pkg
    if entry["apps"]:
        control["X-YuOS-App-Ids"] = ", ".join(entry["apps"])
    (root / "DEBIAN").mkdir()
    (root / "DEBIAN/control").write_bytes(control_bytes(control))
    if entry["package"] == "yuos-app-support":
        postinst = root / "DEBIAN/postinst"
        postinst.write_bytes(SUPPORT_POSTINST)
        postinst.chmod(0o755)
    write_json(root / "usr/share/yuos-app/packages" / f"{entry['package']}.json", {
        **entry, "version": plan["version"], "source_revision": plan["source_revision"],
        "runtime_abi": 1, "format": "yuos.installed-app-package/v1",
    })


def licenses(root, entry):
    destination = root / "usr/share/doc" / entry["package"]
    destination.mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / "LICENSE", destination / "copyright")
    if entry["selection"] in ("support", "sets"):
        source = ROOT / "shared" if entry["selection"] == "support" else None
    else:
        kind, name = source_selection(entry["selection"])
        source, _ = stage.load_package(name, kind)
    if source and source.exists():
        roots = [source] if entry["architecture"] != "all" else [
            path for path in source.iterdir() if path.name != "native"
        ]
        for selected in roots:
            for path in license_files(selected):
                target = destination / "licenses" / path.relative_to(source)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, target)


def stage_payload(root, entry):
    selection = entry["selection"]
    if selection == "support":
        stage.stage_shared(root)
        return
    if selection == "sets":
        return
    kind, name = source_selection(selection)
    source, package = stage.load_package(name, kind)
    installed = entry["apps"]
    stage.stage(name, root, installed, kind=kind)
    python = root / "usr/lib/yuos/python"
    own = package.get("python_library", {})
    keep = own.get("name") if set(own.get("apps", [])).intersection(entry["apps"]) else None
    allowed = {"_shared", "gateway", "canonical_argv.py",
               *stage.python_libraries(source, package, installed)}
    if python.exists():
        for path in python.iterdir():
            if path.name == keep:
                continue
            if path.name not in allowed:
                raise ValueError(f"Unowned staged Python library: {path.name}")
            if path.is_dir() and not path.is_symlink():
                shutil.rmtree(path)
            else:
                path.unlink()
    for relative, destination in config().get("desktop_assets", {}).get(name, {}).items():
        origin = source / relative_path(relative)
        target = root / relative_path(destination)
        shutil.copytree(origin, target, symlinks=True, ignore=stage.IGNORE)
    stage_wheels(name, root, owner=entry["package"])


def native_payload(root, entry):
    if entry["architecture"] == "all":
        return []
    kind, name = source_selection(entry["selection"])
    _, package = stage.load_package(name, kind)
    if package.get("native_kind") != "binary":
        raise ValueError(f"{name} is still a native library, not an independently installable App")
    host = run(["dpkg", "--print-architecture"]).stdout.decode().strip()
    if host != entry["architecture"]:
        raise ValueError("Native packages must be built on their declared Linux architecture")
    require_repository_sdk()
    subprocess.run([
        sys.executable, str(ROOT / "tools/native_build.py"), name, "build", "--release",
        "--target-dir", str(ROOT / "build/release-native-target"), "--install-root", str(root),
    ], check=True, cwd=ROOT)
    native_plan = native_apps.plan(name) if "native_payload" in package else None
    binary_root = root / native_plan.installed_app / "bin" if native_plan else root / "usr/bin"
    resource_roots = (
        [root / native_plan.installed_app / "resources" / path for path in native_plan.private_resources]
        if native_plan else []
    )
    for manifest in (root / "usr/lib/yuos/apps").rglob("app.json"):
        app = json.loads(manifest.read_text())
        if app["runtime"] == "binary":
            if native_plan is None or app["id"] != native_plan.app_id:
                raise ValueError("Native App manifest has no declared package-local payload")
            native_apps.validate_manifest_entries(manifest.parent, app, native_plan.entrypoints)
    return scan_native_payload(root, entry["package"], host, binary_root, resource_roots)


def scan_native_payload(root, package, architecture, binary_root, resource_roots):
    primary_candidates = [
        path for path in sorted(binary_root.rglob("*"))
        if path.is_file() and not path.is_symlink()
    ]
    if not primary_candidates:
        raise ValueError("Native installer produced no real executable")

    def process_primary(path):
        native_apps.validate_elf(path, architecture)
        run(["strip", "--strip-unneeded", path])
        return path

    resource_candidates = []
    for resources in resource_roots:
        for path in sorted(resources.rglob("*")):
            if not path.is_file() or path.is_symlink():
                continue
            with path.open("rb") as stream:
                if stream.read(4) == b"\x7fELF":
                    resource_candidates.append(path)

    def process_resource_elf(path):
        run(["strip", "--strip-unneeded", path])
        shlibs = []
        for line in run(["objdump", "-p", path]).stdout.decode().splitlines():
            soname = re.fullmatch(r"\s+SONAME\s+([a-zA-Z0-9_+-]+)\.so\.(\d+(?:\.\d+)*)", line)
            if soname and path.name == soname[1] + ".so." + soname[2]:
                shlibs.append(f"{soname[1]} {soname[2]} {package}")
        return path, path.parent, shlibs

    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        binaries = list(pool.map(process_primary, primary_candidates))
        resource_results = list(pool.map(process_resource_elf, resource_candidates)) if resource_candidates else []
    private_library_directories = set()
    private_shlibs = []
    for path, parent, shlibs in resource_results:
        binaries.append(path)
        private_library_directories.add(parent)
        private_shlibs.extend(shlibs)
    return scan_native_dependencies(
        root, package, binaries, private_library_directories, private_shlibs,
    )


def scan_native_dependencies(root, package, binaries, library_directories, private_shlibs):
    # dpkg derives each ELF's $ORIGIN from the package root containing DEBIAN.
    # Only the release controller may create that marker; no App control files are accepted.
    marker = root / "DEBIAN"
    marker.mkdir()
    try:
        with tempfile.TemporaryDirectory(prefix=f".{package}-shlibdeps-", dir=root.parent) as scratch:
            debian = Path(scratch) / "debian"
            debian.mkdir()
            (debian / "control").write_text(f"Source: {package}\n\nPackage: {package}\nArchitecture: any\n")
            (debian / "shlibs.local").write_text("\n".join(sorted(set(private_shlibs))) + "\n")
            result = run([
                "dpkg-shlibdeps", "-O",
                f"-x{package}",
                *(f"-l{directory}" for directory in sorted(library_directories)),
                *(f"-e{binary}" for binary in binaries),
            ], cwd=scratch)
        output = result.stdout.decode().strip()
        if not output.startswith("shlibs:Depends="):
            raise ValueError("Native dependency scanner did not report its runtime dependencies")
        return [value.strip() for value in output.removeprefix("shlibs:Depends=").split(",") if value.strip()]
    finally:
        marker.rmdir()


def normalize(root, epoch):
    validate_install_tree(root)
    for path in [*root.rglob("*"), root]:
        mode = path.lstat().st_mode
        if stat.S_ISLNK(mode):
            if not path.resolve().is_relative_to(root.resolve()):
                raise ValueError("Package contains an escaping symlink")
        elif stat.S_ISDIR(mode):
            path.chmod(0o755)
        elif stat.S_ISREG(mode):
            is_exec = bool(mode & 0o111) or path.relative_to(root).as_posix() == "DEBIAN/postinst"
            path.chmod(0o755 if is_exec else 0o644)
        else:
            raise ValueError("Package contains a device or special file")
        os.utime(path, (epoch, epoch), follow_symlinks=False)


def build_record_name(architecture, selection=None):
    if architecture == "all" or selection in (None, "", "all"):
        return f"build-record-{architecture}.json"
    return f"build-record-{architecture}-{selection}.json"


def build(plan, architecture, output, selection=None):
    output = work_path(output)
    selected_entries = [
        entry for entry in plan["packages"]
        if entry["architecture"] == architecture
        and (selection in (None, "", "all") or entry["selection"] == selection)
    ]
    for item in sorted(set(plan["selections"]) if architecture == "all" else {
        entry["selection"] for entry in selected_entries
    }):
        source_closure(item)
    output.mkdir(parents=True, exist_ok=True)
    threads_flag = "--threads-max=0" if len(selected_entries) <= 1 else "--threads-max=2"

    def build_entry(entry):
        artifact = output / f"{entry['package']}_{plan['version']}_{architecture}.deb"
        if artifact.exists():
            raise ValueError(f"Refusing to overwrite an existing release artifact: {artifact.name}")
        root = output / f".stage-{entry['package']}-{architecture}"
        root.mkdir()
        try:
            stage_payload(root, entry)
            extra = native_payload(root, entry)
            validate_install_tree(root, allow_control=False)
            licenses(root, entry)
            write_control(root, entry, plan, extra)
            normalize(root, plan["source_date_epoch"])
            if artifact.exists():
                raise ValueError(f"Refusing to overwrite an existing release artifact: {artifact.name}")
            run(["dpkg-deb", "--root-owner-group", "--uniform-compression", threads_flag,
                 "-Zxz", "-z9", "--build", root, artifact],
                env={"SOURCE_DATE_EPOCH": str(plan["source_date_epoch"])})
            return package_record(artifact)
        finally:
            if root.exists():
                shutil.rmtree(root)

    if len(selected_entries) <= 1:
        records = [build_entry(entry) for entry in selected_entries]
    else:
        with ThreadPoolExecutor(max_workers=WORKERS) as pool:
            records = list(pool.map(build_entry, selected_entries))
    if architecture == "all" and plan["include_fixtures"]:
        with ThreadPoolExecutor(max_workers=WORKERS) as pool:
            built_archives = list(pool.map(
                lambda item: build_archive(plan, item, output), plan["selections"],
            ))
        development = dict(zip(plan["selections"], built_archives))
    else:
        development = {}
    write_json(output / build_record_name(architecture, selection), {
        "format": "yuos.app-build/v1", "plan": plan, "packages": records,
        "development": development,
    })
    return records


def test_selected(plan, architecture, selection=None):
    if architecture == "all":
        selected = [item for item in plan["selections"] if item not in ("support", "sets")]
        products = [item for item in selected if not item.startswith("capability:")]
        capabilities = [item.removeprefix("capability:") for item in selected if item.startswith("capability:")]
        if selected:
            require_repository_sdk()
            arguments = [sys.executable, "tools/test.py", *products]
            if capabilities:
                arguments.extend(["--capability", *capabilities])
            subprocess.run(arguments, check=True, cwd=ROOT)
        elif "support" in plan["selections"]:
            require_repository_sdk()
            subprocess.run([sys.executable, "tools/test.py", "--shared"], check=True, cwd=ROOT)
    else:
        require_repository_sdk()
        for item in sorted({
            entry["selection"] for entry in plan["packages"]
            if entry["architecture"] == architecture
            and (selection in (None, "", "all") or entry["selection"] == selection)
        }):
            _, package = stage.load_package(item, "product")
            if package.get("native_build_system") == "cmake":
                # This graph is qualified by building its real native payload.
                continue
            subprocess.run([sys.executable, "tools/native_build.py", item, "test"], check=True, cwd=ROOT)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    planning = commands.add_parser("plan")
    planning.add_argument("--select", required=True)
    planning.add_argument("--version", required=True)
    planning.add_argument("--fixtures", action="store_true",
                          help="Also publish optional complete source/staging fixture archives")
    planning.add_argument("--output", type=Path, default=ROOT / "build/release-plan.json")
    for command in ("build", "test"):
        action = commands.add_parser(command)
        action.add_argument("--plan", type=Path, required=True)
        action.add_argument("--architecture", choices=["all", "amd64", "arm64"], required=True)
        action.add_argument("--selection")
        if command == "build":
            action.add_argument("--output", type=Path, default=ROOT / "build/release")
    options = parser.parse_args()
    if options.command == "plan":
        plan = make_plan(options.select, options.version, fixtures=options.fixtures)
        write_json(work_path(options.output), plan)
        print(json.dumps(plan["matrix"], separators=(",", ":")))
    else:
        plan = load_plan(options.plan)
        if options.command == "build":
            build(plan, options.architecture, options.output, options.selection)
        else:
            test_selected(plan, options.architecture, options.selection)


if __name__ == "__main__":
    main()
