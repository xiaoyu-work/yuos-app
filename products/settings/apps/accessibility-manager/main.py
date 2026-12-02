"""accessibility-manager — AT-SPI screen reader and Hyprland visual aids."""

import json
import subprocess

from yuos_sdk import policy
from yuos_sdk.app import data_dir


A11Y_STATUS = ("org.a11y.Bus", "/org/a11y/bus", "org.a11y.Status")
# Color-vision simulation matrices (Machado et al. 2009, severity 1.0), row-major.
SIMULATIONS = {
    "protanopia": "0.152286, 1.052583, -0.204868, 0.114503, 0.786281, 0.099216, -0.003882, -0.048116, 1.051998",
    "deuteranopia": "0.367322, 0.860646, -0.227968, 0.280085, 0.672501, 0.047413, -0.011820, 0.042940, 0.968881",
    "tritanopia": "1.255528, -0.076749, -0.178779, -0.078411, 0.930809, 0.147602, 0.004733, 0.691367, 0.303900",
}
SHADER = """#version 300 es
precision highp float;
in vec2 v_texcoord;
uniform sampler2D tex;
out vec4 fragColor;

void main() {{
    vec4 color = texture(tex, v_texcoord);
    vec3 rgb = color.rgb;
    {filter}
    {invert}
    fragColor = vec4(rgb, color.a);
}}
"""


def _run(*argv: str) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _keyword(name: str, value: str) -> None:
    output = _run("hyprctl", "keyword", name, value).strip()
    if output != "ok":
        raise RuntimeError(output)


def _state() -> dict:
    path = data_dir() / "accessibility.json"
    if not path.exists():
        return {"invert": False, "filter": "off"}
    return json.loads(path.read_text())


def _apply_screen_shader(state: dict) -> None:
    (data_dir() / "accessibility.json").write_text(json.dumps(state))
    if not state["invert"] and state["filter"] == "off":
        _keyword("decoration:screen_shader", "[[EMPTY]]")
        return
    color_filter = ""
    if state["filter"] == "greyscale":
        color_filter = "rgb = vec3(dot(rgb, vec3(0.2126, 0.7152, 0.0722)));"
    elif state["filter"] != "off":
        # Daltonize: shift the colors the viewer cannot distinguish into visible channels.
        color_filter = (
            f"vec3 error = rgb - rgb * mat3({SIMULATIONS[state['filter']]});\n"
            "    rgb = clamp(rgb + error * mat3(0.0, 0.0, 0.0, 0.7, 1.0, 0.0, 0.7, 0.0, 1.0), 0.0, 1.0);"
        )
    shader = data_dir() / "screen-shader.frag"
    shader.write_text(
        SHADER.format(filter=color_filter, invert="rgb = 1.0 - rgb;" if state["invert"] else "")
    )
    _keyword("decoration:screen_shader", str(shader))


def status():
    policy.require("sys.observe", name="accessibility")
    screen_reader = _run(
        "busctl", "--user", "--json=short", "get-property", *A11Y_STATUS, "ScreenReaderEnabled"
    )
    zoom = json.loads(_run("hyprctl", "-j", "getoption", "cursor:zoom_factor"))
    return {
        "screen_reader": json.loads(screen_reader)["data"],
        "magnifier": zoom["float"] > 1.0,
        **_state(),
    }


def set_toggle(toggle, state):
    policy.require("ui.accessibility", name="control")
    enabled = state == "on"
    if toggle == "screen-reader":
        _run(
            "busctl", "--user", "set-property", *A11Y_STATUS,
            "ScreenReaderEnabled", "b", str(enabled).lower(),
        )
        if enabled:
            subprocess.Popen(
                ["orca", "--replace"],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
        else:
            # pkill exits 1 when Orca is already stopped, which is the goal.
            subprocess.run(["pkill", "-x", "orca"], check=False)
    elif toggle == "magnifier":
        _keyword("cursor:zoom_factor", "2.0" if enabled else "1.0")
    else:
        _apply_screen_shader({**_state(), "invert": enabled})
    return {toggle: state}


def set_filter(value):
    policy.require("ui.accessibility", name="control")
    _apply_screen_shader({**_state(), "filter": value})
    return {"filter": value}
