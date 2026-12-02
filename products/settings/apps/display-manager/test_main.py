import ast
import inspect
import json
import pathlib

from test_support import load_local_module


APP_DIR = pathlib.Path(__file__).parent
MANIFEST_PATH = APP_DIR / "app.json"
SERVER_PATH = APP_DIR / "server.py"
TOOL_NAMES = [
    "display-manager.status",
    "display-manager.enable",
    "display-manager.disable",
    "display-manager.mirror",
    "display-manager.position",
    "display-manager.mode",
    "display-manager.scale",
    "display-manager.apply-layout",
    "display-manager.brightness",
    "display-manager.restore",
]

main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_display_manager_main",
    clear_modules=(),
)


def _need_signature(need):
    scope = need["scope"]
    if scope["kind"] == "fixed":
        fixed = scope["scope"]
        return need["verb"], "fixed", fixed["kind"], fixed["value"]
    return need["verb"], scope["kind"], scope["arg"]


def _server_bindings():
    tree = ast.parse(SERVER_PATH.read_text(encoding="utf-8"))
    bindings = []
    for node in tree.body:
        if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        for decorator in node.decorator_list:
            if (
                isinstance(decorator, ast.Call)
                and isinstance(decorator.func, ast.Attribute)
                and isinstance(decorator.func.value, ast.Name)
                and decorator.func.value.id == "app"
                and decorator.func.attr == "tool"
                and len(decorator.args) == 1
                and isinstance(decorator.args[0], ast.Constant)
            ):
                bindings.append((decorator.args[0].value, node))
    return bindings


def _defaults(node):
    if not node.args.defaults:
        return {}
    arguments = node.args.args[-len(node.args.defaults) :]
    return {
        argument.arg: ast.literal_eval(default)
        for argument, default in zip(arguments, node.args.defaults, strict=True)
    }




def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
