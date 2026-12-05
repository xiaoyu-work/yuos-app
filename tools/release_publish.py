"""Publish immutable App Releases and a separately authenticated APT snapshot."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import time

from release import build_record_name, load_plan
from release_apt import compose, verify_repository
from release_common import (
    REPO_SETTINGS_TOKEN, ROOT, command_environment, compare_versions, config, digest, identity, json_bytes,
    package_record, relative_path, run, version, work_path, write_json,
)
from release_signing import Signing
from release_development import verify_archive

WORKERS = min(8, os.cpu_count() or 4)


class GitHub:
    def __init__(self):
        self.settings_token = os.environ.pop(REPO_SETTINGS_TOKEN, None)
        self.settings = config()
        self.repository = self.settings["repository"]
        if os.environ.get("GITHUB_REPOSITORY", self.repository) != self.repository:
            raise ValueError("App publication cannot target another repository")

    def api(self, endpoint, *, method="GET", data=None, allowed=(200,)):
        arguments = [
            "gh", "api", "--hostname", "github.com", "--include",
            "--header", "Accept: application/vnd.github+json",
            "--header", "X-GitHub-Api-Version: 2026-03-10", "--method", method,
            f"repos/{self.repository}/{endpoint}".rstrip("/"),
        ]
        payload = None
        if data is not None:
            arguments.extend(["--input", "-"])
            payload = json_bytes(data)
        settings_read = endpoint == "immutable-releases" and method == "GET"
        token = self.settings_token if settings_read else None
        for attempt in range(5):
            response = run(arguments, input=payload, env={"GH_TOKEN": token} if token else None, check=False)
            parts = re.split(rb"\r?\n\r?\n", response.stdout, maxsplit=1)
            status = re.match(rb"HTTP/\S+\s+([0-9]{3})", parts[0])
            if not status or len(parts) != 2:
                raise ValueError("GitHub transport failed; no authenticated HTTP response")
            code = int(status[1])
            if code in allowed and not (response.returncode and code < 400):
                return code, json.loads(parts[1]) if parts[1].strip() else None
            retry_after = re.search(rb"(?im)^retry-after:\s*([0-9]+)\s*$", parts[0])
            if not settings_read and attempt < 4 and (code == 429 or (code == 403 and retry_after)):
                delay = int(retry_after[1]) if retry_after else 2 ** attempt
                time.sleep(max(1, min(delay, 120)))
                continue
            if settings_read and code in (401, 403):
                raise ValueError(
                    f"GitHub could not read immutable-release settings (HTTP {code}). "
                    f"Pass the app-release settings token as {REPO_SETTINGS_TOKEN}, with "
                    f"Administration: read access to {self.repository}."
                )
            raise ValueError(f"GitHub {method} {endpoint} failed with HTTP {code}: {parts[1][:500].decode(errors='replace')}")

    def preflight(self):
        _, repository = self.api("")
        if repository.get("full_name", "").lower() != self.repository.lower() or repository.get("private"):
            raise ValueError("The signed App Pages channel requires its declared public repository")


def release_tag(selection, release_version):
    prefix = "cap-" + selection.removeprefix("capability:") if selection.startswith("capability:") else (
        selection if selection == "sets" else "app-" + selection
    )
    return f"yuos-{prefix}-v{release_version.replace('~', '-')}"


def require_publication_contract(settings):
    if settings.get("integration_contract") != "verified-origin-neutral-app-host":
        raise ValueError(
            "New App publication is blocked pending the generic authenticated App Host/capability/"
            "resource-owner contract; existing protections must not be bypassed. See docs/releases.md."
        )


def verify_artifacts(plan, directory):
    expected = {
        f"{entry['package']}_{plan['version']}_{entry['architecture']}.deb": entry
        for entry in plan["packages"]
    }
    packages = sorted(directory.glob("*.deb"))
    if {path.name for path in packages} != set(expected):
        raise ValueError("Release artifacts do not exactly cover the selected packages and architectures")
    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        records = dict(zip((path.name for path in packages), pool.map(package_record, packages)))
    for name, record in records.items():
        entry = expected[name]
        control = record["control"]
        if control.get("X-YuOS-Source-Revision") != plan["source_revision"] or (
            control.get("X-YuOS-Variant") != entry["variant"]
        ) or control.get("X-YuOS-App-Ids", "") != ", ".join(entry["apps"]):
            raise ValueError("Release artifact metadata does not match the tested plan")
    jobs = plan["matrix"]["include"]
    development = {}
    expected_records = {
        build_record_name(job["architecture"], job.get("selection")): job
        for job in jobs
    }
    if {path.name for path in directory.glob("build-record-*.json")} != set(expected_records):
        raise ValueError("A matrix build record is missing")
    for record_file, job in expected_records.items():
        architecture = job["architecture"]
        selection = job.get("selection")
        report = json.loads((directory / record_file).read_text())
        wanted = [
            record for name, record in records.items()
            if record["architecture"] == architecture
            and (selection in (None, "", "all") or expected[name]["selection"] == selection)
        ]
        if report.get("format") != "yuos.app-build/v1" or report.get("plan") != plan or (
            sorted(report["packages"], key=identity) != sorted(wanted, key=identity)
        ):
            raise ValueError("Matrix build records differ from the Debian artifacts")
        if architecture == "all":
            development = report.get("development", {})
            if set(development) != (set(plan["selections"]) if plan["include_fixtures"] else set()):
                raise ValueError("A selected development fixture archive is missing")
            for item, record in development.items():
                if record.get("selection") != item:
                    raise ValueError("Development archive selection mismatch")
            if development:
                with ThreadPoolExecutor(max_workers=WORKERS) as pool:
                    list(pool.map(
                        lambda record: verify_archive(directory / relative_path(record["filename"]), record, plan),
                        development.values(),
                    ))
        elif report.get("development"):
            raise ValueError("Architecture-independent fixture archives must be built once")
    if {path.name for path in directory.glob("*.tar.xz")} != {record["filename"] for record in development.values()}:
        raise ValueError("Unexpected or missing development fixture archives")
    return packages, development


def assert_initial_publication(github):
    page = 1
    while True:
        _, releases = github.api(f"releases?per_page=100&page={page}")
        if any(release["tag_name"].startswith(("yuos-app-", "yuos-cap-", "yuos-sets-v"))
               for release in releases):
            raise ValueError("Prior App releases exist: restore the authenticated APT state, do not initialize")
        if len(releases) < 100:
            return
        page += 1


def previous_snapshot(github, destination, *, initialize):
    branch = github.settings["state_branch"]
    status, reference = github.api(f"git/ref/heads/{branch}", allowed=(200, 404))
    if status == 404:
        if not initialize:
            raise ValueError("APT state branch is absent; first publication requires --initialize")
        assert_initial_publication(github)
        return None, None
    if initialize:
        raise ValueError("APT state already exists; initialization is forbidden")
    commit = reference["object"]["sha"]
    if reference["object"]["type"] != "commit" or not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("Invalid APT state reference")
    run(["git", "fetch", "--no-tags", "--depth=1", "origin", commit])
    destination = work_path(destination)
    destination.mkdir(parents=True, exist_ok=False)
    # Extract the exact fetched commit, not a later mutable branch response.
    process = subprocess.Popen(
        ["git", "archive", "--format=tar", commit], cwd=ROOT,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=command_environment(),
    )
    try:
        with tarfile.open(fileobj=process.stdout, mode="r|") as archive:
            for member in archive:
                relative = relative_path(member.name.rstrip("/"))
                if relative.parts[0] == ".git" or not (member.isdir() or member.isfile()):
                    raise ValueError("Unsafe APT state archive entry")
                path = destination / relative
                if member.isdir():
                    path.mkdir(parents=True, exist_ok=True)
                else:
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with archive.extractfile(member) as source, path.open("xb") as target:
                        shutil.copyfileobj(source, target)
        _, errors = process.communicate()
        if process.returncode:
            raise ValueError(f"Cannot read authenticated APT state commit: {errors.decode()}")
    finally:
        if process.poll() is None:
            process.kill()
        process.wait()
        process.stdout.close()
        process.stderr.close()
    return destination, commit


def release_assets(plan, selection, packages, directory, signing, *, development, artifact_directory,
                   snapshots=None, build_packages=None, package_records=None):
    target = directory / release_tag(selection, plan["version"])
    target.mkdir(parents=True)
    names = {
        entry["package"] for entry in plan["packages"] if entry["selection"] == selection
    }
    selected = []
    for package in packages:
        path = Path(package)
        if package_records is not None:
            record = package_records[path]
        elif path.name.split("_", 1)[0] not in names:
            continue
        else:
            record = package_record(path)
        if record["package"] in names:
            copied = target / path.name
            shutil.copy2(path, copied)
            if copied.is_symlink() or copied.stat().st_size != record["size"] or digest(copied) != record["sha256"]:
                raise ValueError("Debian release payload changed while preparing immutable assets")
            selected.append(record)
    fixture = development.get(selection)
    if fixture:
        archive = artifact_directory / fixture["filename"]
        verify_archive(archive, fixture, plan)
        shutil.copy2(archive, target / archive.name)
        verify_archive(target / archive.name, fixture, plan)
    snapshot_records = []
    if snapshots:
        from release_store import release_files
        snapshot_records = release_files(snapshots, target)
    metadata = {
        "format": "yuos.app-release-assets/v1", "selection": selection,
        "version": plan["version"], "source_revision": plan["source_revision"],
        "packages": sorted(selected, key=identity),
        "development": fixture,
    }
    if build_packages is not None:
        metadata["build_packages"] = sorted(
            (record for record in build_packages if record["package"] in names), key=identity,
        )
    if snapshot_records:
        metadata["app_snapshots"] = snapshot_records
    write_json(target / "release.json", metadata)
    sums = "".join(f"{digest(path)}  {path.name}\n" for path in sorted(target.iterdir()))
    (target / "SHA256SUMS").write_text(sums)
    signing.sign(target / "SHA256SUMS", target / "SHA256SUMS.asc", armored=True)
    return target


def existing_release(github, tag, revision):
    status, release = github.api(f"releases/tags/{tag}", allowed=(200, 404))
    tag_status, reference = github.api(f"git/ref/tags/{tag}", allowed=(200, 404))
    if tag_status == 200 and (
        reference["object"]["type"] != "commit" or reference["object"]["sha"] != revision
    ):
        raise ValueError(f"Refusing to rebind an existing release tag: {tag}")
    if status == 404:
        if tag_status == 200:
            raise ValueError(f"An existing tag has no completed release: {tag}; use a new version")
        return None
    if tag_status != 200 or release.get("draft") or release.get("immutable") is not True:
        raise ValueError(f"An existing release is not a completed immutable release: {tag}")
    return release


def check_published_versions(github, selections, requested):
    prefixes = {release_tag(selection, ""): selection for selection in selections}
    seen_tags = set()
    page = 1
    while True:
        _, releases = github.api(f"releases?per_page=100&page={page}")
        for published in releases:
            seen_tags.add(published["tag_name"])
            if published.get("draft") or not published.get("immutable"):
                continue
            for prefix, selection in prefixes.items():
                if not published["tag_name"].startswith(prefix):
                    continue
                candidate = published["tag_name"].removeprefix(prefix)
                candidate = re.sub(r"^([0-9]+\.[0-9]+\.[0-9]+)-(alpha|beta|rc)", r"\1~\2", candidate)
                version(candidate)
                if compare_versions(candidate, "gt", requested):
                    raise ValueError(f"A newer immutable release exists for {selection}; version regression refused")
        if len(releases) < 100:
            return seen_tags
        page += 1


def publish_release(github, tag, revision, assets, existing, signing, *, prerelease=False):
    if existing:
        names = {path.name for path in assets.iterdir()}
        if {asset["name"] for asset in existing["assets"]} != names:
            raise ValueError(f"Existing immutable release has different assets: {tag}")
        downloaded = assets.parent / f"{tag}-verified"
        downloaded.mkdir()
        try:
            run(["gh", "release", "download", tag, "--repo", github.repository, "--dir", downloaded])
            signing.verify(downloaded / "SHA256SUMS.asc", downloaded / "SHA256SUMS")
            for name in names - {"SHA256SUMS.asc"}:
                if digest(downloaded / name) != digest(assets / name):
                    raise ValueError(f"Immutable release version collision: {tag}/{name}")
        finally:
            shutil.rmtree(downloaded)
        return
    github.api("git/refs", method="POST", data={"ref": f"refs/tags/{tag}", "sha": revision}, allowed=(201,))
    _, draft = github.api("releases", method="POST", allowed=(201,), data={
        "tag_name": tag, "target_commitish": revision, "draft": True, "name": tag,
        "prerelease": prerelease,
        "body": f"Signed Debian App packages. Source commit: {revision}. "
                "SHA256SUMS is signed by the separately pinned App archive key.",
    })
    run([
        "gh", "release", "upload", tag, "--repo", github.repository,
        *(path for path in sorted(assets.iterdir())),
    ])
    _, published = github.api(f"releases/{draft['id']}", method="PATCH",
                              data={"draft": False, "make_latest": "false"})
    if published.get("immutable") is not True:
        raise ValueError("GitHub did not lock the release; refusing APT publication")
    existing_release(github, tag, revision)


def check_hosting_limits(output):
    for path in output.rglob("*.deb"):
        if path.stat().st_size >= 100_000_000:
            raise ValueError("A .deb exceeds GitHub's state-branch blob limit; do not publish a truncated package")
    if sum(path.stat().st_size for path in output.rglob("*") if path.is_file()) >= 1_000_000_000:
        raise ValueError("Retained APT content exceeds the Pages size limit; no packages were silently discarded")


def compact_previous_snapshot(previous, retained, signing):
    if not previous or not retained:
        return
    has_retired_desktop = any(
        record["package"].endswith("-desktop") for record in retained["packages"]
    )
    if not has_retired_desktop and sum(record["size"] for record in retained["packages"]) < 400_000_000:
        return
    store_index = previous / "store/index.json"
    referenced_shas = set()
    store_doc = None
    if store_index.is_file():
        store_doc = json.loads(store_index.read_text())
        retired = set(config().get("retired_store_apps", ()))
        referenced_shas = {
            app["delivery"]["package_sha256"]
            for app in store_doc.get("apps", [])
            if app.get("id") not in retired
            and isinstance(app.get("delivery"), dict)
            and "package_sha256" in app["delivery"]
        }
    latest_by_pkg = {}
    for record in retained["packages"]:
        key = (record["package"], record["architecture"])
        prior = latest_by_pkg.get(key)
        if prior is None or compare_versions(record["version"], "gt", prior["version"]):
            latest_by_pkg[key] = record
    keep_shas = referenced_shas | {
        record["sha256"]
        for record in latest_by_pkg.values()
        if not record["package"].endswith("-desktop")
    }
    if len(keep_shas) == len(retained["packages"]):
        return
    for record in retained["packages"]:
        if record["sha256"] not in keep_shas:
            deb_path = previous / relative_path(record["filename"])
            if deb_path.is_file():
                deb_path.unlink()
                if deb_path.parent.is_dir() and not any(deb_path.parent.iterdir()):
                    deb_path.parent.rmdir()
    retained["packages"] = [
        record for record in retained["packages"] if record["sha256"] in keep_shas
    ]
    if store_doc is not None:
        store_doc["packages"] = [
            pkg for pkg in store_doc["packages"] if pkg["sha256"] in keep_shas
        ]
        write_json(store_index, store_doc)
        signing.sign(store_index, previous / "store/index.json.asc", armored=True)


def push_snapshot(github, output, previous_commit):
    run(["git", "init", "--quiet", "--initial-branch", github.settings["state_branch"]], cwd=output)
    try:
        run(["git", "remote", "add", "origin", f"https://github.com/{github.repository}.git"], cwd=output)
        if previous_commit:
            run(["git", "fetch", "--quiet", "--no-tags", "--depth=1", "origin", previous_commit], cwd=output)
            run(["git", "update-ref", "HEAD", previous_commit], cwd=output)
        paths = [".nojekyll", "archive-key.asc", "index.html", "pool", "dists"]
        if (output / "store").exists():
            paths.append("store")
        run(["git", "add", "--", *paths], cwd=output)
        run(["git", "-c", "user.name=Yu OS Applications Release",
             "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com",
             "commit", "--quiet", "--message", "Publish authenticated App APT metadata"], cwd=output)
        # An ordinary fast-forward push is also the publication compare-and-swap.
        run(["git", "push", "--quiet", "origin", f"HEAD:refs/heads/{github.settings['state_branch']}"], cwd=output)
    finally:
        shutil.rmtree(output / ".git")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    publishing = commands.add_parser("publish")
    publishing.add_argument("--plan", type=Path, required=True)
    publishing.add_argument("--artifacts", type=Path, required=True)
    publishing.add_argument("--initialize", action="store_true")
    publishing.add_argument("--yu", type=Path, help="Optional provenance-capable CLI")
    publishing.add_argument("--yu-sha256", help="Explicit public executable SHA256")
    publishing.add_argument("--publisher-key-id", help="Trusted App package publisher key ID")
    publishing.add_argument("--publisher-trust", type=Path, help="Trusted App publisher yuos.trust/v1 JSON")
    publishing.add_argument("--app-signing-key", type=Path, help="Private input to the existing public signer")
    for action in (publishing, commands.add_parser("refresh")):
        action.add_argument("--output", type=Path, default=ROOT / "build/apt-publication")
    options = parser.parse_args()
    if options.command == "publish":
        require_publication_contract(config())
    if os.environ.get("GITHUB_REF", "refs/heads/main") != "refs/heads/main":
        raise ValueError("Release and refresh workflows only publish reviewed main-branch code")
    if run(["git", "status", "--porcelain", "--untracked-files=normal"]).stdout:
        raise ValueError("Publication requires a clean, committed App source checkout")
    github = GitHub()
    github.preflight()
    output = work_path(options.output)
    snapshots_root = output.parent / ".app-store-release-snapshots"
    store_output = output.parent / ".app-store-next"
    if output.exists() or snapshots_root.exists() or store_output.exists():
        raise ValueError("Publication requires new APT, authenticated release and Store workspaces")
    plan = load_plan(options.plan) if options.command == "publish" else None
    packages, development = verify_artifacts(plan, options.artifacts) if plan else ([], {})
    previous, commit = previous_snapshot(
        github, output.parent / "apt-previous",
        initialize=options.command == "publish" and options.initialize,
    )
    try:
        with Signing(output.parent / "apt-publish-signing") as signing:
            retained = verify_repository(previous, signing) if previous else None
            signing.import_environment()
            compact_previous_snapshot(previous, retained, signing)
            snapshot_groups, build_packages, provenance = {}, None, None
            from release_store import prepare_release_snapshots, compose as compose_store, refresh
            if plan:
                if any(entry["apps"] for entry in plan["packages"]):
                    if not all((options.publisher_key_id, options.app_signing_key)):
                        raise ValueError("App Store publication requires the publisher key ID and the App signing key")
                    from release_snapshots import Provenance, read_metadata
                    publisher = read_metadata(options.publisher_trust) if options.publisher_trust else None
                    provenance = Provenance(
                        options.yu, options.yu_sha256, options.publisher_key_id, publisher=publisher,
                    )
                packages, snapshot_groups = prepare_release_snapshots(
                    plan, packages, snapshots_root, provenance, signing, options.app_signing_key,
                )
                report = json.loads((snapshots_root / "release-record.json").read_bytes())
                build_packages = report["build_packages"]
            previous_store = previous / "store" if previous and (previous / "store").exists() else None
            next_store = None
            package_records = {}
            if plan:
                package_paths = [Path(path) for path in packages]
                if "packages" in report:
                    by_name = {Path(item["filename"]).name: item for item in report["packages"]}
                    package_records = {path: by_name[path.name] for path in package_paths}
                else:
                    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
                        package_records = dict(zip(package_paths, pool.map(package_record, package_paths)))
            if plan and (snapshot_groups or previous_store):
                store_packages = list(packages)
                if retained and not previous_store:
                    keys = {identity(record) for record in package_records.values()}
                    store_packages.extend(previous / record["filename"] for record in retained["packages"]
                                          if identity(record) not in keys)
                compose_store(
                    [directory for values in snapshot_groups.values() for directory in values],
                    store_output, provenance, signing, packages=store_packages, previous=previous_store,
                )
                next_store = store_output
            elif previous_store:
                shutil.copytree(previous_store, store_output)
                refresh(store_output, signing)
                next_store = store_output
            compose_kwargs = {"previous": previous, "initialize": previous is None, "store": next_store}
            if retained is not None:
                compose_kwargs["verified_previous"] = retained
            compose(packages, output, signing, **compose_kwargs)
            check_hosting_limits(output)
            if plan:
                seen_releases = check_published_versions(github, plan["selections"], plan["version"])
                assets_root = output.parent / "immutable-app-releases"
                assets_root.mkdir()
                try:
                    if seen_releases is None:
                        existing = {
                            selection: existing_release(github, release_tag(selection, plan["version"]),
                                                        plan["source_revision"])
                            for selection in plan["selections"]
                        }
                    else:
                        _, matching_refs = github.api("git/matching-refs/tags/yuos-")
                        known_tags = seen_releases | {
                            item["ref"].removeprefix("refs/tags/")
                            for item in (matching_refs or [])
                            if isinstance(item, dict) and isinstance(item.get("ref"), str)
                        }
                        existing = {
                            selection: (
                                existing_release(github, tag, plan["source_revision"])
                                if (tag := release_tag(selection, plan["version"])) in known_tags
                                else None
                            )
                            for selection in plan["selections"]
                        }
                    for selection in plan["selections"]:
                        assets = release_assets(plan, selection, packages, assets_root, signing,
                                                development=development, artifact_directory=options.artifacts,
                                                snapshots=snapshot_groups.get(selection),
                                                build_packages=build_packages, package_records=package_records)
                        publish_release(github, release_tag(selection, plan["version"]),
                                        plan["source_revision"], assets, existing[selection], signing,
                                        prerelease="~" in plan["version"])
                finally:
                    shutil.rmtree(assets_root)
            push_snapshot(github, output, commit)
            verify_repository(output, signing)
    finally:
        for directory in (snapshots_root, store_output):
            if directory.exists():
                shutil.rmtree(directory)
        if previous:
            shutil.rmtree(previous)
    print(f"Verified signed App APT snapshot ready for Pages: {output}")


if __name__ == "__main__":
    main()
