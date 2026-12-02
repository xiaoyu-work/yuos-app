import base64
import json
import os
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

from test_support import load_local_module

APP_DIR = pathlib.Path(__file__).resolve().parent
main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_browser_attached_main",
    clear_modules=(),
)


class ManifestContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.manifest = json.loads((APP_DIR / "app.json").read_text(encoding="utf-8"))

    def test_manifest_is_mcp_only(self) -> None:
        self.assertNotIn("operations", self.manifest)
        self.assertEqual(len(self.manifest["mcp"]["tools"]), 11)
        self.assertEqual(self.manifest["permissions"], ["browser", "memory", "screen"])
        server = (APP_DIR / "server.py").read_text(encoding="utf-8")
        self.assertIn("App.from_manifest()", server)
        self.assertNotIn("serve_manifest_operations", server)
        self.assertNotIn("def run(", (APP_DIR / "main.py").read_text(encoding="utf-8"))

    def test_tab_ids_are_typed_integers(self) -> None:
        for tool in self.manifest["mcp"]["tools"]:
            tab_id = next(
                (arg for arg in tool.get("args", []) if arg["name"] == "tab_id"),
                None,
            )
            if tab_id is not None:
                self.assertEqual(tab_id["kind"], "integer")


class BrowserOperationTests(unittest.TestCase):
    def setUp(self) -> None:
        alias = mock.patch.dict(sys.modules, {"main": main})
        alias.start()
        self.addCleanup(alias.stop)

    @mock.patch("main.browser_bridge.request")
    def test_tab_listing(
        self,
        request: mock.Mock,
    ) -> None:
        request.return_value = {
            "tabs": [
                {
                    "id": 1,
                    "title": "Example",
                    "url": "https://example.com/",
                    "active": True,
                }
            ]
        }
        self.assertEqual(main.tabs_list()["tabs"][0]["id"], 1)

    @mock.patch("main.browser_bridge.request")
    def test_page_action_dispatches_query(
        self,
        request: mock.Mock,
    ) -> None:
        request.return_value = {"matches": [], "total": 0, "truncated": False}
        result = main.dom_query(9, "main", "https://Example.COM/path")
        self.assertEqual(result["total"], 0)
        request.assert_called_once_with(
            "dom.query",
            tab_id=9,
            page_url="https://Example.COM/path",
            selector="main",
        )

    @mock.patch("main.browser_bridge.request", return_value={"verified": False})
    def test_follow_dispatches_without_automatic_retry(
        self, request: mock.Mock,
    ) -> None:
        origin = "https://Example.COM/path"
        self.assertEqual(main.follow_link(9, "doc#fixture:link#1", origin), {"verified": False})
        request.assert_called_once_with(
            "nav.follow", tab_id=9, page_url=origin, reference="doc#fixture:link#1",
        )

    @mock.patch("main.memory.remember")
    @mock.patch("main.browser_bridge.request")
    def test_navigation_memory_failure_propagates(
        self,
        request: mock.Mock,
        remember: mock.Mock,
    ) -> None:
        request.return_value = {
            "navigated": 4,
            "url": "https://example.com/login?token=secret",
        }
        remember.side_effect = RuntimeError("memory unavailable")
        with self.assertRaisesRegex(RuntimeError, "memory unavailable"):
            main.navigate(4, "https://example.com/login?token=secret")
        self.assertEqual(
            remember.call_args.kwargs["text"],
            "Navigated browser tab 4 to host example.com:443",
        )

    @mock.patch("main.atomic_create_bytes")
    @mock.patch("main.browser_bridge.request")
    def test_screenshot_is_validated_and_written_atomically(
        self,
        request: mock.Mock,
        atomic_write: mock.Mock,
    ) -> None:
        image = b"\x89PNG\r\n\x1a\ncontents"
        request.return_value = {"data": base64.b64encode(image).decode()}
        result = main.page_screenshot(
            3,
            "capture.png",
            "https://example.com/dashboard",
        )
        self.assertEqual(result["bytes"], len(image))
        atomic_write.assert_called_once_with(
            result["saved"],
            image,
            mode=0o600,
        )

    @mock.patch("main.atomic_create_bytes")
    @mock.patch("main.browser_bridge.request", return_value={"data": "not base64!"})
    def test_invalid_screenshot_is_not_written(
        self,
        _request: mock.Mock,
        atomic_write: mock.Mock,
    ) -> None:
        with self.assertRaisesRegex(RuntimeError, "invalid base64"):
            main.page_screenshot(3, "capture.png", "https://example.com/")
        atomic_write.assert_not_called()

    @mock.patch("main.browser_bridge.request")
    def test_screenshot_refuses_to_replace_an_existing_path(
        self,
        request: mock.Mock,
    ) -> None:
        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "capture.png"
            output.write_bytes(b"existing")
            with self.assertRaisesRegex(ValueError, "new path"):
                main.page_screenshot(3, str(output), "https://example.com/")
        request.assert_not_called()

    @mock.patch("main.browser_bridge.request")
    def test_screenshot_refuses_a_dangling_output_symlink(
        self,
        request: mock.Mock,
    ) -> None:
        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "capture.png"
            output.symlink_to(pathlib.Path(directory) / "missing.png")
            with self.assertRaisesRegex(ValueError, "new path"):
                main.page_screenshot(3, str(output), "https://example.com/")
        request.assert_not_called()

    def test_atomic_screenshot_create_never_replaces_a_racing_file(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "capture.png"
            main.atomic_create_bytes(str(output), b"first", mode=0o600)
            self.assertEqual(os.stat(output).st_mode & 0o777, 0o600)
            with self.assertRaises(FileExistsError):
                main.atomic_create_bytes(str(output), b"second", mode=0o600)
            self.assertEqual(output.read_bytes(), b"first")


if __name__ == "__main__":
    unittest.main()


def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
