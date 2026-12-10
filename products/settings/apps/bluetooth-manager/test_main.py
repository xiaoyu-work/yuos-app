import ast
import inspect
import json
import pathlib

from test_support import load_local_module


APP_DIR = pathlib.Path(__file__).parent
MANIFEST_PATH = APP_DIR / "app.json"
SERVER_PATH = APP_DIR / "server.py"

main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_bluetooth_manager_main",
    clear_modules=(),
)


def test_manifest_and_handlers_are_mcp_only_and_aligned():
    manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
    assert "operations" not in manifest

    tools = {
        tool["name"]: tool
        for tool in manifest["mcp"]["tools"]
    }
    expected_names = {
        "bluetooth-manager.widget_devices",
        "bluetooth-manager.status",
        "bluetooth-manager.power",
        "bluetooth-manager.scan",
        "bluetooth-manager.pair",
        "bluetooth-manager.pair-status",
        "bluetooth-manager.pair-respond",
        "bluetooth-manager.pair-cancel",
        "bluetooth-manager.connect",
        "bluetooth-manager.disconnect",
        "bluetooth-manager.trust",
        "bluetooth-manager.untrust",
        "bluetooth-manager.forget",
    }
    assert set(tools) == expected_names
    power_args = {
        argument["name"]: argument
        for argument in tools["bluetooth-manager.power"]["args"]
    }
    assert power_args["state"]["choices"] == ["on", "off"]
    scan_args = {
        argument["name"]: argument
        for argument in tools["bluetooth-manager.scan"]["args"]
    }
    assert scan_args["seconds"]["default"] == 10

    server_source = SERVER_PATH.read_text(encoding="utf-8")
    assert "serve_manifest_operations" not in server_source
    assert server_source.count("App.from_manifest()") == 1
    server_tree = ast.parse(server_source)
    bindings = {}
    for node in server_tree.body:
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
                bindings[decorator.args[0].value] = node
    assert set(bindings) == expected_names

    for name, tool in tools.items():
        expected_args = tool.get("args", [])
        expected_arg_names = [argument["name"] for argument in expected_args]
        expected_defaults = {
            argument["name"]: argument["default"]
            for argument in expected_args
            if "default" in argument
        }

        server_handler = bindings[name]
        assert [argument.arg for argument in server_handler.args.args] == expected_arg_names
        assert all(argument.annotation is not None for argument in server_handler.args.args)
        server_defaults = {}
        if server_handler.args.defaults:
            default_args = server_handler.args.args[-len(server_handler.args.defaults):]
            server_defaults = {
                argument.arg: ast.literal_eval(default)
                for argument, default in zip(
                    default_args,
                    server_handler.args.defaults,
                    strict=True,
                )
            }
        assert server_defaults == expected_defaults

        function_name = name.removeprefix("bluetooth-manager.").replace("-", "_")
        implementation = getattr(main, function_name)
        signature = inspect.signature(implementation)
        assert list(signature.parameters) == expected_arg_names
        assert all(
            parameter.annotation is not inspect.Signature.empty
            for parameter in signature.parameters.values()
        )
        assert {
            parameter_name: parameter.default
            for parameter_name, parameter in signature.parameters.items()
            if parameter.default is not inspect.Signature.empty
        } == expected_defaults
        assert signature.return_annotation is not inspect.Signature.empty

    assert not hasattr(main, "run")
    assert "canonical_argv" not in (APP_DIR / "main.py").read_text(encoding="utf-8")
