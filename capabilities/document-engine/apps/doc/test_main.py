import json
import os
import sys
import types
from pathlib import Path
from unittest import mock

import pytest

from test_support import authenticated_mcp_params, load_local_module


pytestmark = pytest.mark.skipif(
    sys.platform != "linux" or not hasattr(os, "O_NOFOLLOW"),
    reason="the document app's descriptor-safe contract targets Yu OS Linux",
)


@pytest.fixture
def doc_app():
    return load_local_module(Path(__file__).with_name("main.py"), "doc_app_main")


@pytest.fixture
def sdk_app(monkeypatch, doc_app):
    monkeypatch.setenv("YUOS_APP_MANIFEST", str(Path(__file__).with_name("app.json")))
    monkeypatch.setenv("YUOS_APP_ID", "doc")
    with mock.patch.dict(sys.modules, {"main": doc_app}), mock.patch(
        "yuos_sdk.mcp.App.serve", autospec=True,
    ) as serve:
        load_local_module(Path(__file__).with_name("server.py"), "doc_app_server")
    serve.assert_called_once()
    return serve.call_args.args[0]


def _call(app, command, arguments):
    return app._handle_request(
        "tools/call",
        authenticated_mcp_params({"name": f"doc.{command}", "arguments": arguments}),
        True,
    )


def _ai_response(text="Presented document"):
    return types.SimpleNamespace(
        text=text, model="fixture-model", provider="fixture-provider",
        usage=types.SimpleNamespace(input_tokens=10, output_tokens=5, units=15),
        budget=types.SimpleNamespace(period="fixture", units_used=15, units_cap=200000),
        review=types.SimpleNamespace(safety="strict", prompt_redacted=False),
    )














def _swap_during_authorization(
    monkeypatch,
    doc_app,
    requested,
    replacement,
    *,
    verb="fs.read",
):
    authorized_path = os.path.realpath(requested)

    def require(actual_verb, *, path=None, **_scope):
        assert actual_verb == verb
        assert path == authorized_path
        requested.unlink()
        requested.symlink_to(replacement)

    monkeypatch.setattr(doc_app.policy, "require", require)












def test_canonical_inline_flag_and_delimited_text_reach_handler(monkeypatch, doc_app):
    monkeypatch.setattr(
        doc_app.sys,
        "stdin",
        types.SimpleNamespace(
            isatty=lambda: False,
            read=lambda: "piped input must not replace positional text",
        ),
    )
    monkeypatch.setattr(doc_app, "_ai_call", lambda **kwargs: kwargs)

    result = doc_app.run(
        "rewrite",
        ["--instruction=--urgent", "--", "--file"],
    )

    assert result["text"] == "--file"
    assert result["source"] is None


def test_real_packaged_readers_survive_symlink_swap(
    tmp_path,
    monkeypatch,
    doc_app,
):
    fitz = pytest.importorskip("fitz")
    docx = pytest.importorskip("docx")
    openpyxl = pytest.importorskip("openpyxl")
    pptx = pytest.importorskip("pptx")
    from pptx.util import Inches

    def write_pdf(path, text):
        document = fitz.open()
        page = document.new_page()
        page.insert_text((72, 72), text)
        document.save(path)
        document.close()

    def write_docx(path, text):
        document = docx.Document()
        document.add_paragraph(text)
        document.save(path)

    def write_xlsx(path, text):
        workbook = openpyxl.Workbook()
        workbook.active["A1"] = text
        workbook.save(path)
        workbook.close()

    def write_pptx(path, text):
        presentation = pptx.Presentation()
        slide = presentation.slides.add_slide(presentation.slide_layouts[6])
        box = slide.shapes.add_textbox(
            Inches(1),
            Inches(1),
            Inches(5),
            Inches(1),
        )
        box.text = text
        presentation.save(path)

    writers = {
        ".pdf": write_pdf,
        ".docx": write_docx,
        ".xlsx": write_xlsx,
        ".pptx": write_pptx,
    }
    for suffix, writer in writers.items():
        requested = tmp_path / f"real{suffix}"
        replacement = tmp_path / f"secret-real{suffix}"
        writer(requested, f"authorized {suffix}")
        writer(replacement, f"secret {suffix}")
        _swap_during_authorization(
            monkeypatch,
            doc_app,
            requested,
            replacement,
        )

        result = doc_app.cmd_read([str(requested)])

        assert "authorized" in result["content"]
        assert "secret" not in result["content"]




