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


def test_manifest_and_handlers_are_mcp_only_and_aligned():
    manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
    assert "operations" not in manifest

    tools = manifest["mcp"]["tools"]
    assert [tool["name"] for tool in tools] == TOOL_NAMES
    tool_map = {tool["name"]: tool for tool in tools}

    mirror_args = tool_map["display-manager.mirror"]["args"]
    assert [argument["name"] for argument in mirror_args] == [
        "output",
        "source_output",
    ]

    mode_args = {
        argument["name"]: argument
        for argument in tool_map["display-manager.mode"]["args"]
    }
    assert list(mode_args) == [
        "output",
        "width",
        "height",
        "adaptive_sync",
        "refresh",
        "scale",
        "x",
        "y",
        "transform",
    ]
    for name in ("adaptive_sync", "refresh", "scale", "x", "y", "transform"):
        assert mode_args[name]["binding"] == "flag"
    assert mode_args["adaptive_sync"]["choices"] == [
        "true",
        "automatic",
        "false",
    ]
    assert mode_args["transform"]["choices"] == [
        "normal",
        "rotate90",
        "rotate180",
        "rotate270",
        "flipped",
        "flipped90",
        "flipped180",
        "flipped270",
    ]

    for name in ("apply-layout", "restore"):
        assert tool_map[f"display-manager.{name}"]["args"][-1]["choices"] == [True]

    observe = [("sys.observe", "fixed", "name", "display")]
    manage = [("device.display", "fixed", "name", "manage")]
    assert [
        _need_signature(need)
        for need in tool_map["display-manager.status"]["needs"]
    ] == observe
    for name in (
        "enable",
        "disable",
        "mirror",
        "position",
        "mode",
        "scale",
        "brightness",
        "restore",
    ):
        assert [
            _need_signature(need)
            for need in tool_map[f"display-manager.{name}"]["needs"]
        ] == manage
    assert [
        _need_signature(need)
        for need in tool_map["display-manager.apply-layout"]["needs"]
    ] == [
        ("device.display", "fixed", "name", "manage"),
        ("fs.read", "from-arg", "source"),
    ]

    server_source = SERVER_PATH.read_text(encoding="utf-8")
    assert "serve_manifest_operations" not in server_source
    assert server_source.count("App.from_manifest()") == 1
    bindings = _server_bindings()
    assert len(bindings) == len(TOOL_NAMES)
    assert [name for name, _node in bindings] == TOOL_NAMES

    for tool_name, node in bindings:
        arguments = tool_map[tool_name].get("args", [])
        expected_names = [argument["name"] for argument in arguments]
        expected_defaults = {
            argument["name"]: argument.get("default")
            for argument in arguments
            if not argument.get("required", False)
        }
        assert [argument.arg for argument in node.args.args] == expected_names
        assert all(argument.annotation is not None for argument in node.args.args)
        assert _defaults(node) == expected_defaults

        function_name = tool_name.removeprefix("display-manager.").replace("-", "_")
        implementation = getattr(main, function_name)
        signature = inspect.signature(implementation)
        assert list(signature.parameters) == expected_names
        assert all(
            parameter.annotation is not inspect.Signature.empty
            for parameter in signature.parameters.values()
        )
        assert {
            name: parameter.default
            for name, parameter in signature.parameters.items()
            if parameter.default is not inspect.Signature.empty
        } == expected_defaults
        assert signature.return_annotation is not inspect.Signature.empty

    assert not hasattr(main, "run")
    assert "canonical_argv" not in (APP_DIR / "main.py").read_text(encoding="utf-8")
