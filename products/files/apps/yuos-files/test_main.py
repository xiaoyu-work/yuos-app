"""Native identity, source ownership and shared Files business behavior."""

import json
import os
from pathlib import Path
import types
from unittest import mock

import pytest

from test_support import load_local_module

PRODUCT = Path(__file__).resolve().parents[2]
ROOT = PRODUCT.parents[1]
NATIVE = PRODUCT / "native/yuos-files"


@pytest.fixture
def bridge(monkeypatch, tmp_path):
    monkeypatch.setenv("YUOS_OWNER_HOME", str(tmp_path))
    module = load_local_module(NATIVE / "product_bridge.py", "files_native_bridge")
    module.fs = load_local_module(PRODUCT / "apps/fs/main.py", "files_native_fs")
    module.recoll = load_local_module(PRODUCT / "apps/docs/main.py", "files_native_recoll")
    module.document = load_local_module(
        PRODUCT / "python/yuos_files/document.py", "files_native_document",
    )
    with mock.patch.object(getattr(module, "policy", mock.MagicMock()), "require") as require:
        module.require_fixture = require
        yield module


def invoke(bridge, operation, **arguments):
    return bridge.dispatch({"operation": operation, "arguments": arguments})




def test_standalone_build_preserves_original_toolkit_patches(tmp_path):
    import tomllib
    build = load_local_module(ROOT / "tools/native_build.py", "files_native_build")
    toolkit = tmp_path / "platform/desktop/toolkit"
    destination = tmp_path / "generated"
    build.prepare("files", toolkit, destination)
    manifest = tomllib.loads((destination / "Cargo.toml").read_text())
    assert manifest["dependencies"]["libcosmic"]["git"] == "https://github.com/pop-os/libcosmic.git"
    assert manifest["patch"]["https://github.com/pop-os/libcosmic.git"]["libcosmic"]["path"] == str(toolkit)
    assert manifest["workspace"]["members"] == ["yuos-files-applet"]
    assert manifest["features"]["default"] == [
        "bzip2", "dbus-config", "desktop", "gvfs", "io-uring",
        "lzma-rust2", "notify", "wayland", "wgpu",
    ]
    applet = tomllib.loads((destination / "yuos-files-applet/Cargo.toml").read_text())
    assert applet["dependencies"]["yuos-files"] == {
        "path": "..", "default-features": False,
        "features": ["desktop", "gvfs", "wayland", "desktop-applet"],
    }
    assert (destination / "Cargo.lock").read_bytes() == (NATIVE / "Cargo.lock").read_bytes()


def test_stages_complete_source_both_binaries_and_package_separation(tmp_path):
    native = load_local_module(ROOT / "tools/stage_native.py", "files_native_stage")
    stage = load_local_module(ROOT / "tools/stage.py", "files_stage")
    assert native.stage("files", tmp_path / "native") == ["yuos-files"]
    staged = tmp_path / "native/yuos-files"
    for path in NATIVE.rglob("*"):
        if path.is_file() and "__pycache__" not in path.parts:
            assert (staged / path.relative_to(NATIVE)).read_bytes() == path.read_bytes()
    assert (staged / "yuos-files-applet/Cargo.toml").is_file()
    assert (staged / "fs_backend.py").read_bytes() == (PRODUCT / "apps/fs/main.py").read_bytes()
    assert (staged / "recoll_backend.py").read_bytes() == (PRODUCT / "apps/docs/main.py").read_bytes()
    assert stage.stage("files", tmp_path / "desktop", ["yuos-files"]) == ["yuos-files"]
    assert not (tmp_path / "desktop/usr/lib/yuos/python").exists()
    assert stage.stage("files", tmp_path / "agent", ["fs", "docs"]) == ["fs", "docs"]
    assert (tmp_path / "agent/usr/lib/yuos/python/yuos_files/document.py").is_file()




@pytest.mark.parametrize(("suffix", "body", "expected"), [
    ("txt", "hello", "hello"), ("json", '{"a":1}', '"a": 1'),
    ("csv", "a,b\n1,2\n", '"b": "2"'), ("md", "# Title", "# Title"),
])
def test_shared_document_formats(bridge, tmp_path, suffix, body, expected):
    path = tmp_path / f"document.{suffix}"
    path.write_text(body)
    assert expected in invoke(bridge, "document", path=str(path))["content"]


def test_gui_mutation_snapshots_original_bytes_and_mcp_environment_is_rejected(
    bridge, monkeypatch, tmp_path,
):
    file = tmp_path / "file"
    file.write_bytes(b"before")
    monkeypatch.setenv("YUOS_SESSION", "gui-session")
    monkeypatch.delenv("YUOS_MCP_SERVER", raising=False)
    seen = []
    with mock.patch.object(bridge.fs.snapshot, "snapshot", side_effect=lambda path, op, **kw:
                           seen.append((Path(path).read_bytes(), op, kw))):
        invoke(bridge, "write_bytes", path=str(file), content=[0, 255, 65])
    assert file.read_bytes() == b"\x00\xffA"
    assert seen == [(b"before", "write_bytes", {"session_id": "gui-session"})]
    monkeypatch.setenv("YUOS_MCP_SERVER", "1")
    with pytest.raises(ValueError, match="MCP process"):
        invoke(bridge, "rm", path=str(file))
    assert file.exists()






def test_summary_memory_retains_files_identity_and_surfaces_denial(bridge):
    with mock.patch.object(bridge.memory, "remember", return_value={"ok": True}) as remember:
        invoke(bridge, "remember", path="/work/a", text="Summary\nsecond line")
    assert remember.call_args.kwargs["source"] == "yuos-files"
    assert remember.call_args.kwargs["text"] == "Summarised document /work/a: Summary"
