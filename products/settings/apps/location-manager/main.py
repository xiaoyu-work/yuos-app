"""location-manager — GeoClue2 fixes and offline timezone suggestions."""

import math
import os
import subprocess

from yuos_sdk import policy


# GeoClue2 accuracy levels (GClueAccuracyLevel).
LEVELS = {"country": 1, "city": 4, "neighborhood": 5, "street": 6, "exact": 8}
WHERE_AM_I = "/usr/libexec/geoclue-2.0/demos/where-am-i"
ZONES = "/usr/share/zoneinfo/zone1970.tab"


def _locate(accuracy: str) -> dict:
    # A GeoClue2 client lives only as long as its D-Bus connection, so use
    # GeoClue's own where-am-i client and stop it after the first fix.
    process = subprocess.Popen(
        [WHERE_AM_I, "--accuracy-level", str(LEVELS[accuracy]), "--timeout", "30"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env={**os.environ, "LC_ALL": "C.UTF-8"},
    )
    fix = {}
    for line in process.stdout:
        key, _, value = line.partition(":")
        if key.strip() in {"Latitude", "Longitude", "Accuracy"}:
            fix[key.strip().lower()] = float(value.split()[0].rstrip("°"))
        if len(fix) == 3:
            break
    process.kill()
    _, errors = process.communicate()
    if len(fix) != 3:
        raise RuntimeError(errors.strip() or "GeoClue returned no location")
    return {"accuracy_level": accuracy, **fix}


def _degrees(value: str, width: int) -> float:
    """Parse one ISO 6709 coordinate (±DDMM[SS] or ±DDDMM[SS])."""
    digits = value[1:]
    degrees = int(digits[:width]) + int(digits[width : width + 2]) / 60
    degrees += int(digits[width + 2 :] or 0) / 3600
    return -degrees if value[0] == "-" else degrees


def _nearest_timezone(latitude: float, longitude: float) -> str:
    best, closest = "", -2.0
    lat, lon = math.radians(latitude), math.radians(longitude)
    with open(ZONES, encoding="utf-8") as table:
        for line in table:
            if line.startswith("#"):
                continue
            _, coordinates, zone = line.split("\t")[:3]
            split = max(coordinates.rfind("+"), coordinates.rfind("-"))
            zone_lat = math.radians(_degrees(coordinates[:split], 2))
            zone_lon = math.radians(_degrees(coordinates[split:], 3))
            # Cosine of the great-circle angle: larger means closer.
            similarity = math.sin(lat) * math.sin(zone_lat) + math.cos(lat) * math.cos(
                zone_lat
            ) * math.cos(lon - zone_lon)
            if similarity > closest:
                best, closest = zone.strip(), similarity
    return best


def query(action, accuracy="city"):
    policy.require("device.location", wild=True)
    fix = _locate(accuracy)
    if action == "timezone":
        return {
            **fix,
            "timezone": _nearest_timezone(fix["latitude"], fix["longitude"]),
        }
    return fix
