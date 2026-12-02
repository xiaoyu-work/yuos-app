"""Complete nested Settings workspace and default pages."""

import json
import os
from pathlib import Path
import tomllib
from test_support import load_local_module

PRODUCT = Path(__file__).resolve().parents[1]
ROOT = PRODUCT.parents[1]
NATIVE = PRODUCT / "native/yuos-settings"


def test_native_staging_preserves_all_sources_resources_and_modes(tmp_path):
    stage = load_local_module(ROOT / "tools/stage_native.py", "settings_stage_native")
    assert stage.stage("settings", tmp_path) == ["yuos-settings"]
    for path in NATIVE.rglob("*"):
        output = tmp_path / "yuos-settings" / path.relative_to(NATIVE)
        if path.is_symlink():
            assert output.is_symlink() and os.readlink(output) == os.readlink(path)
        elif path.is_file():
            assert output.read_bytes() == path.read_bytes()
            assert output.stat().st_mode == path.stat().st_mode


def test_original_nested_workspace_patches_and_full_default_graph(tmp_path):
    native = load_local_module(ROOT / "tools/native_build.py", "settings_native_build")
    output = tmp_path / "settings"
    native.prepare("settings", tmp_path / "platform/desktop/toolkit", output)
    cargo = tomllib.loads((output / "Cargo.toml").read_text())
    assert cargo["workspace"]["members"] == ["yuos-settings", "crates/*", "page", "pages/*", "subscriptions/*"]
    assert cargo["workspace"]["default-members"] == ["yuos-settings"]
    patches = cargo["patch"]
    assert patches["https://github.com/pop-os/libcosmic"]["libcosmic"]["path"] == str(tmp_path / "platform/desktop/toolkit")
    assert patches["https://github.com/pop-os/cosmic-protocols"]["cosmic-protocols"]["rev"] == "d0e95be"
    assert patches["crates-io"]["atspi"]["git"] == "https://github.com/wash2/atspi"
    main = tomllib.loads((output / "yuos-settings/Cargo.toml").read_text())
    assert main["features"]["default"] == ["a11y", "linux", "single-instance", "wgpu"]
    assert len([feature for feature in main["features"]["linux"] if feature.startswith("page-")]) == 16
    for library in ("yuos-sdk",):
        assert main["dependencies"][library]["path"] == str(tmp_path / "platform" / library / "rust")
    assert (output / "Cargo.lock").read_bytes() == (NATIVE / "Cargo.lock").read_bytes()
    for path in ("i18n/en/yuos_settings.ftl", "page/src/lib.rs", "pages/wallpapers/src/lib.rs",
                 "subscriptions/sound/src/lib.rs", "resources/default_schema", "debian/copyright"):
        assert (output / path).exists(), path


def test_permission_restoration_has_no_app_owned_approval_transport():
    sources = [
        NATIVE / "yuos-settings/src/permissions.rs",
        NATIVE / "yuos-settings/src/pages/applications/permissions.rs",
        NATIVE / "yuos-settings/src/mcp.rs",
    ]
    for source in sources:
        text = source.read_text()
        for forbidden in ("pkexec", "yuos-approval-helper", "permissions::decide",
                          "Message::Decide", "SystemReview", "yuosd_client"):
            assert forbidden not in text, (source, forbidden)
    client = sources[0].read_text()
    assert "yu_call_json_with_binary" in client
    assert '"/usr/local/bin/yu"' in client and '"__app-permissions"' in client
    cargo = tomllib.loads((NATIVE / "yuos-settings/Cargo.toml").read_text())
    assert "yuosd-client" not in cargo["dependencies"]
    labels = (NATIVE / "i18n/en/yuos_settings.ftl").read_text()
    assert "app-permissions-approve =" not in labels
    assert "app-permissions-deny =" not in labels
    assert "app-permissions-review-in-os =" in labels
    assert "yu review" in labels


def test_permission_manifest_preserves_request_only_tools_and_signed_ceiling():
    manifest = json.loads((PRODUCT / "apps/yuos-settings/app.json").read_text())
    tools = {tool["name"]: tool for tool in manifest["mcp"]["tools"]}
    assert set(tools) == {
        "settings.list_pages", "settings.search", "settings.open",
        "settings.permissions_list", "settings.permissions_show",
        "settings.permissions_request", "settings.permissions_revoke",
    }
    for action in ("list", "show", "request", "revoke"):
        needs = tools[f"settings.permissions_{action}"]["needs"]
        assert len(needs) == 1
        assert needs[0]["verb"] == "sys.permissions"
        assert needs[0]["scope"] == {
            "kind": "fixed", "scope": {"kind": "name", "value": "manage"},
        }
    request = tools["settings.permissions_request"]
    assert [arg["name"] for arg in request["args"]] == ["app_id", "permission_id", "reason"]
    assert "OS approval gate or yu review" in request["summary"]["en"]


def test_system_authority_is_never_installed_or_removed_by_the_product():
    installer = (NATIVE / "justfile").read_text()
    debian = (NATIVE / "debian/install").read_text()
    assert "polkit" not in installer
    for path in ("rules.d/yuos-settings.rules", "actions/com.yuos.Settings.Users.policy"):
        assert not (NATIVE / "resources/polkit-1" / path).exists()
        assert f"/usr/share/polkit-1/{path}" not in debian
