import ast
from concurrent.futures import ThreadPoolExecutor
import json
import os
import pathlib
import sqlite3
import sys
from types import SimpleNamespace
from unittest import mock

import pytest

from test_support import authenticated_mcp_params, load_local_module, mcp_process


APP_DIR = pathlib.Path(__file__).parent
MANIFEST_PATH = APP_DIR / "app.json"
SERVER_PATH = APP_DIR / "server.py"
TOOL_NAMES = [
    "db.query",
    "db.exec",
    "db.tables",
    "db.schema",
    "db.databases",
]

main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_db_main",
    clear_modules=(),
)


def _server_bindings() -> dict[str, ast.FunctionDef]:
    bindings: dict[str, ast.FunctionDef] = {}
    for node in ast.parse(SERVER_PATH.read_text(encoding="utf-8")).body:
        if not isinstance(node, ast.FunctionDef):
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
                and isinstance(decorator.args[0].value, str)
            ):
                bindings[decorator.args[0].value] = node
    return bindings


def _argument_contract(function: ast.FunctionDef) -> tuple[list[str], list[str]]:
    return (
        [argument.arg for argument in function.args.args],
        [
            ast.unparse(argument.annotation)
            for argument in function.args.args
            if argument.annotation is not None
        ],
    )


def _from_database(verb: str) -> list[dict[str, object]]:
    return [
        {
            "verb": verb,
            "scope": {"kind": "from-arg", "arg": "database"},
            "why": {
                "en": {
                    "data.db.read": "Read rows from the database you asked to query.",
                    "data.db.write": "Modify the database you asked to execute SQL on.",
                }[verb]
            },
        }
    ]




@pytest.fixture(autouse=True)
def isolated_database(tmp_path, monkeypatch):
    monkeypatch.setattr(main, "DB_DIR", str(tmp_path / "db"))
    with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require") as require:
        yield require


def _create_database(name: str = "testdb", rows: int = 0) -> pathlib.Path:
    path = pathlib.Path(main._db_path(name))
    with sqlite3.connect(path) as connection:
        connection.execute(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, val TEXT)"
        )
        connection.executemany(
            "INSERT INTO items (id, val) VALUES (?, ?)",
            ((index, f"row_{index}") for index in range(rows)),
        )
    return path
























def test_valid_database_name_resolves_under_database_directory():
    path = pathlib.Path(main._db_path("safe_name-1.test"))

    assert path.parent == pathlib.Path(main.DB_DIR).resolve()


@pytest.fixture
def sdk_app(tmp_path):
    log = tmp_path / "policy.jsonl"
    decision = tmp_path / "decision.json"
    decision.write_text('{"decision":"allow"}')
    policy = tmp_path / "yu"
    policy.write_text(
        f"#!{sys.executable}\n"
        "import json, pathlib, sys\n"
        "assert sys.argv[1:4] == ['--wire=1', '__policy', 'check']\n"
        f"with open({str(log)!r}, 'a') as log:\n"
        "    log.write(json.dumps(sys.argv[4:]) + '\\n')\n"
        f"decision = json.loads(pathlib.Path({str(decision)!r}).read_text())\n"
        "print(json.dumps({'ok': True, 'wire_version': 1, 'data': decision}))\n"
    )
    policy.chmod(0o755)
    with mcp_process(APP_DIR, env={
        **os.environ, "YUOS_DATA_DIR": str(tmp_path), "YUOS_KERNEL_BIN": str(policy),
    }) as request:
        yield SimpleNamespace(request=request, log=log, decision=decision)


def _policy_calls(app):
    if not app.log.exists():
        return []
    return [json.loads(line) for line in app.log.read_text().splitlines()]


def _call(app, command, arguments):
    return app.request(
        "tools/call",
        authenticated_mcp_params({"name": f"db.{command}", "arguments": arguments}),
    )
























def test_failed_single_statement_rolls_back_and_releases_its_transaction():
    main.execute("atomic", "CREATE TABLE items (value TEXT UNIQUE)")
    with pytest.raises(RuntimeError, match="database execution failed"):
        main.execute("atomic", "INSERT OR FAIL INTO items VALUES ('same'), ('same')")
    assert main.query("atomic", "SELECT value FROM items")["rows"] == []
    with pytest.raises(RuntimeError, match="one statement"):
        main.execute("atomic", "INSERT INTO items VALUES ('bad'); DELETE FROM items")
    assert main.query("atomic", "SELECT value FROM items")["rows"] == []
    assert main.execute("atomic", "INSERT INTO items VALUES ('committed')")["rows_affected"] == 1
    assert main.query("atomic", "SELECT value FROM items")["rows"] == [["committed"]]


@pytest.mark.parametrize(("handler", "args", "error"), [
    (main.query, ("testdb", "SELECT * FROM items"), None),
    (main.query, ("testdb", "DELETE FROM items"), RuntimeError),
    (main.execute, ("testdb", "INSERT INTO items VALUES (1, 'stored')"), None),
    (main.execute, ("testdb", "INSERT INTO missing VALUES (1)"), RuntimeError),
    (main.tables, ("testdb",), None),
    (main.schema, ("testdb", "items"), None),
    (main.schema, ("testdb", "missing"), ValueError),
    (main.databases, (), None),
])
def test_connections_close_on_success_and_failure(monkeypatch, handler, args, error):
    _create_database()
    original_connect = sqlite3.connect
    connections = []

    def connect(*args, **kwargs):
        connection = original_connect(*args, **kwargs)
        connections.append(connection)
        return connection

    monkeypatch.setattr(sqlite3, "connect", connect)
    if error:
        with pytest.raises(error):
            handler(*args)
    else:
        handler(*args)
    assert connections
    for connection in connections:
        with pytest.raises(sqlite3.ProgrammingError, match="closed"):
            connection.execute("SELECT 1")


def test_concurrent_statements_commit_without_lost_updates():
    main.execute("counter", "CREATE TABLE counts (value INTEGER)")
    main.execute("counter", "INSERT INTO counts VALUES (0)")
    with ThreadPoolExecutor(max_workers=4) as executor:
        results = list(executor.map(
            lambda _: main.execute("counter", "UPDATE counts SET value = value + 1"),
            range(40),
        ))
    assert all(result["rows_affected"] == 1 for result in results)
    assert main.query("counter", "SELECT value FROM counts")["rows"] == [[40]]


def test_database_enumeration_filters_unsafe_filenames():
    _create_database("valid")
    for name in (".hidden.db", "a..b.db", "bad name.db", "unrelated.txt"):
        (pathlib.Path(main.DB_DIR) / name).write_bytes(b"not a database")
    assert [entry["name"] for entry in main.databases()["databases"]] == ["valid"]
