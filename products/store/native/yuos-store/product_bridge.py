"""Private adapters over Store's compiled-in package commands."""



def dispatch(request):
    operation, args = request["operation"], request["arguments"]
    if operation == "search":
        return backend.cmd_search(["--limit", str(args["limit"]), "--", args["query"]])
    if operation == "installed":
        return backend.cmd_list([])
    if operation == "show":
        return backend.cmd_show([args["name"]])
    raise ValueError("unknown private Store operation")


try:
    result = dispatch(json.load(sys.stdin))
    print(json.dumps(result))
    if result.get("error"):
        raise SystemExit(1)
except (PermissionError, OSError, RuntimeError, ValueError, TypeError, KeyError) as error:
    print(json.dumps({"error": str(error)}))
    raise SystemExit(1)
