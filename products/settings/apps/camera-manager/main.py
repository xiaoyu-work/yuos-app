"""camera-manager — PipeWire camera discovery and still capture with ffmpeg."""

import json
import subprocess

from yuos_sdk import policy


CODECS = {"png": "png", "jpeg": "mjpeg"}


def _run(*argv: str) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _cameras() -> list[dict]:
    return [
        {
            "node_id": item["id"],
            "serial": int(props["object.serial"]),
            "name": props.get("node.description") or props.get("node.name"),
            "device": props.get("api.v4l2.path"),
        }
        for item in json.loads(_run("pw-dump"))
        if item["type"] == "PipeWire:Interface:Node"
        for props in [item["info"]["props"]]
        if props.get("media.class") == "Video/Source"
    ]


def status() -> dict:
    policy.require("sys.observe", name="camera")
    return {"cameras": _cameras()}


def capture(
    node_id: int,
    expected_serial: int,
    destination: str,
    image_format: str,
    width: int = 1280,
    height: int = 720,
) -> dict:
    policy.require("device.camera", name="capture")
    policy.require("fs.write", path=destination)
    cameras = [
        camera
        for camera in _cameras()
        if camera["node_id"] == node_id and camera["serial"] == expected_serial
    ]
    if not cameras or not cameras[0]["device"]:
        raise RuntimeError(f"camera node {node_id} (serial {expected_serial}) not found")
    _run(
        "ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error",
        "-f", "v4l2", "-video_size", f"{width}x{height}", "-i", cameras[0]["device"],
        "-frames:v", "1", "-c:v", CODECS[image_format], "-f", "image2",
        "-n", destination,
    )
    return {
        "destination": destination,
        "format": image_format,
        "width": width,
        "height": height,
        "node_id": node_id,
    }
