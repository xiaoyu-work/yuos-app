from yuos_sdk.mcp import App

from main import image, web


app = App.from_manifest()


@app.tool("search.web")
def search_web(
    query: str,
    max_results: int = 5,
    engine: str = "auto",
) -> dict[str, object]:
    return web(query, max_results, engine)


@app.tool("search.image")
def search_image(
    query: str,
    max_results: int = 5,
    engine: str = "auto",
) -> dict[str, object]:
    return image(query, max_results, engine)


if __name__ == "__main__":
    app.serve()
