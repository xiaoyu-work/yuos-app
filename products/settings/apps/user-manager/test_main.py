import ast
import json
import pathlib

from test_support import load_local_module


APP_DIR = pathlib.Path(__file__).parent
MANIFEST_PATH = APP_DIR / "app.json"
SERVER_PATH = APP_DIR / "server.py"

main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_user_manager_main",
    clear_modules=(),
)


def _need_signature(need):
    scope = need["scope"]
    if scope["kind"] == "fixed":
        fixed = scope["scope"]
        return need["verb"], "fixed", fixed["kind"], fixed["value"]
    return need["verb"], scope["kind"], scope["arg"]


def _server_signatures():
    tree = ast.parse(SERVER_PATH.read_text(encoding="utf-8"))
    signatures = {}
    for node in tree.body:
        if not isinstance(node, ast.FunctionDef):
            continue
        tool_name = None
        for decorator in node.decorator_list:
            if (
                isinstance(decorator, ast.Call)
                and isinstance(decorator.func, ast.Attribute)
                and decorator.func.attr == "tool"
                and len(decorator.args) == 1
                and isinstance(decorator.args[0], ast.Constant)
            ):
                tool_name = decorator.args[0].value
        if tool_name is None:
            continue
        names = [argument.arg for argument in node.args.args]
        default_names = names[len(names) - len(node.args.defaults) :]
        defaults = {
            name: ast.literal_eval(default)
            for name, default in zip(default_names, node.args.defaults)
        }
        signatures[tool_name] = (names, defaults)
    return signatures




def test_server_handlers_match_manifest_argument_names_and_defaults():
    assert _server_signatures() == {
        "user-manager.status": ([], {}),
        "user-manager.create-user": (
            ["user", "groups", "full_name", "shell"],
            {"groups": None, "full_name": None, "shell": None},
        ),
        "user-manager.delete-user": (["user", "confirm"], {}),
        "user-manager.lock-user": (["user"], {}),
        "user-manager.unlock-user": (["user"], {}),
        "user-manager.set-shell": (["user", "shell"], {}),
        "user-manager.set-password": (["user", "credential"], {}),
        "user-manager.create-group": (["group"], {}),
        "user-manager.delete-group": (["group", "confirm"], {}),
        "user-manager.add-to-group": (["user", "group"], {}),
        "user-manager.remove-from-group": (["user", "group"], {}),
        "user-manager.restore": (["backup_token", "confirm"], {}),
    }
