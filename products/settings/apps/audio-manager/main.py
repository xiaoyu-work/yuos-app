"""audio-manager — PipeWire and WirePlumber control through wpctl."""

import json
import subprocess



SINK = "@DEFAULT_AUDIO_SINK@"
SOURCE = "@DEFAULT_AUDIO_SOURCE@"


def _run(*argv: str) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _objects() -> list[dict]:
    return json.loads(_run("pw-dump"))


def _node(item: dict, default: str | None) -> dict:
    props = item["info"]["props"]
    controls = (item["info"]["params"].get("Props") or [{}])[0]
    volumes = controls.get("channelVolumes") or [0.0]
    return {
        "node_id": item["id"],
        "name": props.get("node.name"),
        "description": props.get("node.description"),
        "device_id": props.get("device.id"),
        # PipeWire stores linear channel volumes; wpctl shows the cubic root.
        "volume": round(max(volumes) ** (1 / 3) * 100),
        "muted": controls.get("mute"),
        "default": props.get("node.name") == default,
    }


def _device(item: dict) -> dict:
    props = item["info"]["props"]
    params = item["info"]["params"]
    return {
        "device_id": item["id"],
        "name": props.get("device.name"),
        "description": props.get("device.description"),
        "profile": (params.get("Profile") or [{}])[0].get("index"),
        "profiles": [
            {key: profile.get(key) for key in ("index", "name", "description", "available")}
            for profile in params.get("EnumProfile", [])
        ],
        "routes": [
            {
                key: route.get(key)
                for key in ("index", "name", "description", "direction", "available")
            }
            for route in params.get("EnumRoute", [])
        ],
    }


def status() -> dict:
    pass
    objects = _objects()
    defaults = {
        entry["key"]: entry["value"].get("name")
        for item in objects
        if item["type"] == "PipeWire:Interface:Metadata"
        and item["props"].get("metadata.name") == "default"
        for entry in item.get("metadata") or []
        if isinstance(entry.get("value"), dict)
    }

    def nodes(media_class: str, default_key: str) -> list[dict]:
        return [
            _node(item, defaults.get(default_key))
            for item in objects
            if item["type"] == "PipeWire:Interface:Node"
            and item["info"]["props"].get("media.class") == media_class
        ]

    return {
        "outputs": nodes("Audio/Sink", "default.audio.sink"),
        "inputs": nodes("Audio/Source", "default.audio.source"),
        "devices": [
            _device(item)
            for item in objects
            if item["type"] == "PipeWire:Interface:Device"
            and item["info"]["props"].get("media.class") == "Audio/Device"
        ],
    }


def _set_volume(target: str, percent: int) -> dict:
    _run("wpctl", "set-volume", "--limit", "1.5", target, f"{percent}%")
    return {"target": target, "volume": percent}


def _set_mute(target: str, state: str) -> dict:
    _run("wpctl", "set-mute", target, {"on": "1", "off": "0"}.get(state, state))
    return {"target": target, "mute": state}


def _set_route(node_id: int, route_index: int) -> dict:
    items = [item for item in _objects() if item["id"] == node_id]
    if not items:
        raise RuntimeError(f"PipeWire node {node_id} not found")
    props = items[0]["info"]["props"]
    device_id = props["device.id"]
    route = (
        f"{{ index: {route_index}, device: {props['card.profile.device']}, save: true }}"
    )
    _run("pw-cli", "set-param", str(device_id), "Route", route)
    return {"node_id": node_id, "device_id": device_id, "route_index": route_index}


def output_volume(percent: int) -> dict:
    pass
    return _set_volume(SINK, percent)


def input_volume(percent: int) -> dict:
    pass
    return _set_volume(SOURCE, percent)


def output_mute(state: str) -> dict:
    pass
    return _set_mute(SINK, state)


def input_mute(state: str) -> dict:
    pass
    return _set_mute(SOURCE, state)


def output_default(node_id: int) -> dict:
    pass
    _run("wpctl", "set-default", str(node_id))
    return {"default_output": node_id}


def input_default(node_id: int) -> dict:
    pass
    _run("wpctl", "set-default", str(node_id))
    return {"default_input": node_id}


def output_route(node_id: int, route_index: int) -> dict:
    pass
    return _set_route(node_id, route_index)


def input_route(node_id: int, route_index: int) -> dict:
    pass
    return _set_route(node_id, route_index)


def profile(device_id: int, profile_index: int) -> dict:
    pass
    _run("wpctl", "set-profile", str(device_id), str(profile_index))
    return {"device_id": device_id, "profile_index": profile_index}


def widget_sound() -> dict:
    current = status()

    def default(nodes: list[dict]) -> dict | None:
        return next((node for node in nodes if node["default"]), None)

    output = default(current["outputs"])
    source = default(current["inputs"])
    items = [
        {
            "title": (node["description"] or node["name"] or "Unknown")[:120],
            "detail": f"{label} · {'Muted' if node['muted'] else str(node['volume']) + '%'}",
        }
        for label, node in (("Output", output), ("Input", source))
        if node
    ]
    return {
        "title": "Sound",
        "detail": ("Muted" if output["muted"] else f"{output['volume']}%") if output else "No output",
        "items": items,
        "actions": [{"id": "mute", "arguments": {"state": "toggle"}}],
        "refresh_seconds": 30,
    }
