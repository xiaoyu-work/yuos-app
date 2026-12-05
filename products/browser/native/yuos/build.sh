#!/usr/bin/env bash
set -euo pipefail

if ! command -v docker >/dev/null; then
    echo "Yu Browser inherits Helium's Linux build: Docker with Buildx is required." >&2
    exit 1
fi

here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
app_root=$(cd -- "$here/../../../.." && pwd)
upstream="$here/../helium/linux"
stage="$app_root/build/yu-browser"
patch_name="yu-ai-side-panel.patch"
inputs=$(sha256sum "$upstream/revision.txt" \
    "$upstream/helium-chromium/"{chromium_version,revision}.txt \
    "$here/$patch_name")

if [[ -f "$stage/build/src/.downloaded.stamp" ]] &&
    ! cmp -s "$stage/.yuos-inputs" <(printf '%s\n' "$inputs"); then
    echo "Yu Browser source inputs changed; move $stage/build/src aside and retry." >&2
    exit 1
fi

mkdir -p "$stage"
rsync -a --exclude=/build/ --exclude=/.git/ --exclude=/patches/series \
    "$upstream/" "$stage/"
install -m 0644 "$here/$patch_name" "$stage/patches/$patch_name"
{
    cat "$upstream/patches/series"
    printf '\n%s\n' "$patch_name"
} > "$stage/patches/series"
printf '%s\n' "$inputs" > "$stage/.yuos-inputs"

exec env -u CI bash "$stage/scripts/docker-build.sh"
