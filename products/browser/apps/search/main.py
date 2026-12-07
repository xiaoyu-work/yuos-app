"""Headless browser web and image search for Yu OS."""

from __future__ import annotations

from yuos_sdk import browser_bridge


MAX_RESULTS_DEFAULT = 5
MAX_RESULTS_LIMIT = 10
MAX_QUERY_CHARS = 2048
DEFAULT_TIMEOUT_SECS = 25
ENGINES = frozenset({"auto", "google", "duckduckgo", "bing"})


def _validate_request(
    query: object,
    max_results: object,
    engine: object,
) -> tuple[str, int, str]:
    if (
        not isinstance(query, str)
        or not query.strip()
        or len(query) > MAX_QUERY_CHARS
    ):
        raise ValueError(
            f"query must be a non-empty string of at most {MAX_QUERY_CHARS} characters"
        )
    if (
        type(max_results) is not int
        or not 1 <= max_results <= MAX_RESULTS_LIMIT
    ):
        raise ValueError(f"max_results must be between 1 and {MAX_RESULTS_LIMIT}")
    if not isinstance(engine, str) or engine not in ENGINES:
        raise ValueError("engine must be auto, google, duckduckgo, or bing")
    return query.strip(), max_results, engine


def _search(
    kind: str,
    query: str,
    max_results: int,
    engine: str,
) -> dict[str, object]:
    query, max_results, engine = _validate_request(query, max_results, engine)
    return browser_bridge.request(
        "search",
        kind=kind,
        query=query,
        engine=engine,
        max_results=max_results,
        timeout_secs=DEFAULT_TIMEOUT_SECS,
    )


def web(
    query: str,
    max_results: int = MAX_RESULTS_DEFAULT,
    engine: str = "auto",
) -> dict[str, object]:
    return _search("web", query, max_results, engine)


def image(
    query: str,
    max_results: int = MAX_RESULTS_DEFAULT,
    engine: str = "auto",
) -> dict[str, object]:
    return _search("image", query, max_results, engine)
