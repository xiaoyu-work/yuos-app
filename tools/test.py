"""Run declared App tests with the repository SDK and local library exports."""

import argparse
import os
import subprocess
import sys

from pathlib import Path
from stage import ROOT, app_entries, load_package, python_libraries


def source_tests(source, package):
    declared = [source / path for path in package["tests"]]
    automatic = [
        app / "test_main.py" for app in app_entries(source, package).values()
        if (app / "test_main.py").is_file()
    ]
    return list(dict.fromkeys([*automatic, *declared]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("product", nargs="*")
    parser.add_argument("--capability", nargs="+", default=[])
    parser.add_argument("--shared", action="store_true", help="Run shared App library contracts")
    options = parser.parse_args()
    if not options.product and not options.capability and not options.shared:
        parser.error("select a product, --capability source group, or --shared")
    packages = [
        *(load_package(name) for name in options.product),
        *(load_package(name, "capability") for name in options.capability),
    ]
    paths = [ROOT / "yuos-sdk/python/src"]
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    tests = []
    for product, package in packages:
        apps = app_entries(product, package)
        paths.extend(path.parent for path in python_libraries(product, package, list(apps)).values())
        tests.extend(source_tests(product, package))
    env["PYTHONPATH"] = os.pathsep.join(map(str, dict.fromkeys([ROOT / "tests", *paths])))
    tests.extend([
        ROOT / "tests" / "shared",
        ROOT / "tests" / "test_manifest_contracts.py",
        ROOT / "tests" / "test_stage.py",
    ])
    subprocess.run([sys.executable, "-m", "pytest", "-q", "--import-mode=importlib",
                    *map(str, tests)],
                   cwd=ROOT, env=env, check=True)


if __name__ == "__main__":
    main()
