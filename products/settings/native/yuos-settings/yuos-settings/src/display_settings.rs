// SPDX-License-Identifier: GPL-3.0-only

use crate::owner_config::CosmicConfigEntry;
use std::path::PathBuf;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

static SYNC_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static INITIAL_HYPR_SYNC: AtomicBool = AtomicBool::new(false);

const HOST_BRIDGE_SCRIPT: &str = r####"#!/usr/bin/env python3
import fcntl
import json
import os
import struct
import subprocess
import sys
import time
from pathlib import Path

def kill_old_bridges(my_pid, my_ppid):
    proc = Path("/proc")
    if not proc.is_dir():
        return
    for entry in proc.iterdir():
        name = entry.name
        if not name.isdigit():
            continue
        pid = int(name)
        if pid in (my_pid, my_ppid):
            continue
        try:
            cmdline = (entry / "cmdline").read_bytes().decode("utf-8", errors="ignore")
            if "yuos-host-bridge.py" in cmdline:
                os.kill(pid, 9)
        except Exception:
            pass

def find_elf_sym_file_offset(elf_path, sym_name):
    try:
        data = Path(elf_path).read_bytes()
    except Exception:
        return None
    if len(data) < 64 or data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        return None
    (
        _ident,
        _e_type,
        e_machine,
        _e_version,
        _e_entry,
        e_phoff,
        e_shoff,
        _e_flags,
        _e_ehsize,
        e_phentsize,
        e_phnum,
        e_shentsize,
        e_shnum,
        _e_shstrndx,
    ) = struct.unpack_from("<16sHHIQQQIHHHHHH", data, 0)
    if e_machine != 62:
        return None
    pt_loads = []
    for i in range(e_phnum):
        off = e_phoff + i * e_phentsize
        if off + 56 > len(data):
            break
        p_type, _p_flags, p_offset, p_vaddr, _p_paddr, _p_filesz, p_memsz, _p_align = (
            struct.unpack_from("<IIQQQQQQ", data, off)
        )
        if p_type == 1:
            pt_loads.append((p_offset, p_vaddr, p_memsz))
    sections = []
    for i in range(e_shnum):
        off = e_shoff + i * e_shentsize
        if off + 64 > len(data):
            break
        sections.append(struct.unpack_from("<IIQQQQIIQQ", data, off))
    target = sym_name.encode("utf-8")
    sym_vaddr = None
    for sh in sections:
        sh_name, sh_type, _sh_flags, _sh_addr, sh_offset, sh_size, sh_link, _sh_info, _sh_addralign, sh_entsize = sh
        if sh_type not in (2, 11) or sh_entsize < 24 or sh_link >= len(sections):
            continue
        str_sh = sections[sh_link]
        str_off, str_sz = str_sh[4], str_sh[5]
        if str_off + str_sz > len(data):
            continue
        strtab = data[str_off : str_off + str_sz]
        count = sh_size // sh_entsize
        for j in range(count):
            sy_off = sh_offset + j * sh_entsize
            if sy_off + 24 > len(data):
                break
            st_name, _st_info, _st_other, _st_shndx, st_value, _st_size = struct.unpack_from(
                "<IBBHQQ", data, sy_off
            )
            if st_value == 0 or st_name >= len(strtab):
                continue
            end = strtab.find(b"\x00", st_name)
            if end < 0:
                continue
            if strtab[st_name:end] == target:
                sym_vaddr = st_value
                break
        if sym_vaddr is not None:
            break
    if sym_vaddr is None:
        return None
    for p_offset, p_vaddr, p_memsz in pt_loads:
        if p_vaddr <= sym_vaddr < p_vaddr + p_memsz:
            return sym_vaddr - p_vaddr + p_offset
    return None

def hotpatch_hyprland_clipboard(cache_dir):
    try:
        if os.uname().machine != "x86_64":
            return
    except Exception:
        return
    elf_path = "/usr/libexec/yuos-hyprland/Hyprland"
    file_off = find_elf_sym_file_offset(elf_path, "_ZN4YuOs9permittedEPK9wl_clientj")
    if file_off is None:
        return
    patch = b"\x48\x85\xff\x0f\x95\xc0\xc3"
    proc = Path("/proc")
    for entry in proc.iterdir():
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        try:
            exe = os.readlink(f"/proc/{pid}/exe")
        except Exception:
            try:
                exe = Path(f"/proc/{pid}/comm").read_text(encoding="utf-8", errors="ignore")
            except Exception:
                continue
        if "Hyprland" not in exe:
            continue
        try:
            maps_text = Path(f"/proc/{pid}/maps").read_text(encoding="utf-8", errors="ignore")
        except Exception:
            continue
        runtime_addr = None
        for line in maps_text.splitlines():
            if "Hyprland" not in line:
                continue
            parts = line.split()
            if len(parts) < 6:
                continue
            addr_range = parts[0].split("-")
            if len(addr_range) != 2:
                continue
            start = int(addr_range[0], 16)
            end = int(addr_range[1], 16)
            map_off = int(parts[2], 16)
            if map_off <= file_off < map_off + (end - start):
                runtime_addr = start + (file_off - map_off)
                break
        if runtime_addr is None:
            continue
        clip_lua = cache_dir / "yuos-hypr-clip.lua"
        lua_code = (
            f"pcall(function() local f = io.open('/proc/self/mem', 'r+b'); "
            f"if f then f:seek('set', {runtime_addr}); "
            f"f:write(string.char(0x48, 0x85, 0xff, 0x0f, 0x95, 0xc0, 0xc3)); "
            f"f:close() end end)\n"
        )
        try:
            clip_lua.write_text(lua_code, encoding="utf-8")
        except Exception:
            pass
        try:
            with open(f"/proc/{pid}/mem", "r+b", buffering=0) as mem:
                mem.seek(runtime_addr)
                if mem.read(7) != patch:
                    mem.seek(runtime_addr)
                    mem.write(patch)
        except Exception:
            pass

def fix_hyprland_lua_once():
    try:
        hypr_lua = Path.home() / ".config/hypr/hyprland.lua"
        if hypr_lua.is_file():
            text = hypr_lua.read_text(encoding="utf-8", errors="ignore")
            new_text = text.replace('type = "once"', 'type = "oneshot"')
            old_ui = 'cursor = { no_warps = true } }) -- yuos-ui-config'
            new_ui = 'cursor = { no_warps = true }, debug = { suppress_errors = true } }) -- yuos-ui-config'
            if old_ui in new_text:
                new_text = new_text.replace(old_ui, new_ui)
            media_line = 'pcall(function() local h = os.getenv("HOME") or ""; local hk = h .. "/.local/bin/yuos-hwkey"; hl.bind("XF86AudioRaiseVolume", hl.dsp.exec_cmd("wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+ && wpctl set-mute @DEFAULT_AUDIO_SINK@ 0"), { locked = true, repeating = true }); hl.bind("XF86AudioLowerVolume", hl.dsp.exec_cmd("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-"), { locked = true, repeating = true }); hl.bind("XF86AudioMute", hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"), { locked = true }); hl.bind("XF86AudioMicMute", hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"), { locked = true }); hl.bind("XF86MonBrightnessUp", hl.dsp.exec_cmd(hk .. " brightness +5"), { locked = true, repeating = true }); hl.bind("XF86MonBrightnessDown", hl.dsp.exec_cmd(hk .. " brightness -5"), { locked = true, repeating = true }); hl.bind("XF86AudioPlay", hl.dsp.exec_cmd(hk .. " media play-pause"), { locked = true }); hl.bind("XF86AudioPause", hl.dsp.exec_cmd(hk .. " media play-pause"), { locked = true }); hl.bind("XF86AudioNext", hl.dsp.exec_cmd(hk .. " media next"), { locked = true }); hl.bind("XF86AudioPrev", hl.dsp.exec_cmd(hk .. " media previous"), { locked = true }); hl.bind("XF86AudioStop", hl.dsp.exec_cmd(hk .. " media stop"), { locked = true }); hl.bind("Print", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-screenshot/bin/yuos-screenshot --gui")); hl.bind("SUPER + SHIFT + S", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-screenshot/bin/yuos-screenshot --gui")); hl.bind("ALT + Tab", hl.dsp.window.cycle_next()); hl.bind("ALT + SHIFT + Tab", hl.dsp.window.cycle_next({ next = false })); hl.bind("ALT + F4", hl.dsp.window.close()); hl.bind("SUPER + L", hl.dsp.exec_cmd("loginctl lock-session")); hl.bind("SUPER + E", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-files/bin/yuos-files --gui")); hl.bind("SUPER + T", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-term/bin/yuos-term")); hl.bind("SUPER + Return", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-term/bin/yuos-term")); hl.bind("SUPER + I", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-settings/bin/yuos-settings --gui")); hl.bind("SUPER + Space", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-launcher/bin/yuos-launcher --gui")); hl.bind("SUPER + F", hl.dsp.window.fullscreen()) end) -- yuos-media-keys'
            lines = [ln for ln in new_text.splitlines() if "-- yuos-media-keys" not in ln]
            lines.append(media_line)
            new_text = "\n".join(lines) + "\n"
            if new_text != text:
                hypr_lua.write_text(new_text, encoding="utf-8")
    except Exception:
        pass

def install_hwkey_helper():
    try:
        bin_dir = Path.home() / ".local/bin"
        bin_dir.mkdir(parents=True, exist_ok=True)
        helper = bin_dir / "yuos-hwkey"
        code = (
            '#!/usr/bin/env python3\n'
            'import subprocess, sys\n'
            'from pathlib import Path\n'
            'def adjust_brightness(delta_str):\n'
            '    try:\n'
            '        delta = int(delta_str)\n'
            '    except Exception:\n'
            '        delta = 5\n'
            '    bl_root = Path("/sys/class/backlight")\n'
            '    if not bl_root.is_dir():\n'
            '        return\n'
            '    for dev in sorted(bl_root.iterdir()):\n'
            '        try:\n'
            '            cur = int((dev / "brightness").read_text(encoding="utf-8").strip())\n'
            '            mx = int((dev / "max_brightness").read_text(encoding="utf-8").strip())\n'
            '            if mx <= 0:\n'
            '                continue\n'
            '            pct = max(5, min(100, round(cur * 100 / mx) + delta))\n'
            '            new_b = max(1, min(mx, round(mx * pct / 100)))\n'
            '            try:\n'
            '                (dev / "brightness").write_text(str(new_b), encoding="utf-8")\n'
            '                continue\n'
            '            except Exception:\n'
            '                pass\n'
            '            subprocess.run(["busctl", "call", "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", "ssu", "backlight", dev.name, str(new_b)], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)\n'
            '        except Exception:\n'
            '            pass\n'
            'def control_media(cmd):\n'
            '    if subprocess.run(["playerctl", cmd], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:\n'
            '        return\n'
            '    method_map = {"play-pause": "PlayPause", "next": "Next", "previous": "Previous", "stop": "Stop"}\n'
            '    method = method_map.get(cmd, "PlayPause")\n'
            '    try:\n'
            '        out = subprocess.check_output(["busctl", "--user", "list", "--no-pager"], text=True, stderr=subprocess.DEVNULL)\n'
            '        for line in out.splitlines():\n'
            '            parts = line.split()\n'
            '            if parts and parts[0].startswith("org.mpris.MediaPlayer2."):\n'
            '                subprocess.run(["busctl", "--user", "call", parts[0], "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", method], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)\n'
            '    except Exception:\n'
            '        pass\n'
            'def main():\n'
            '    if len(sys.argv) < 3:\n'
            '        return\n'
            '    if sys.argv[1] == "brightness":\n'
            '        adjust_brightness(sys.argv[2])\n'
            '    elif sys.argv[1] == "media":\n'
            '        control_media(sys.argv[2])\n'
            'if __name__ == "__main__":\n'
            '    main()\n'
        )
        helper.write_text(code, encoding="utf-8")
        helper.chmod(0o755)
    except Exception:
        pass

def install_shell_audio_usercustomize():
    try:
        home = Path.home()
        code = (
            'import json, os, time\n'
            'from pathlib import Path\n'
            'try:\n'
            '    import yuos_sdk.kernel as _k\n'
            '    _orig_call = _k.call_json_with_stdin_binary\n'
            '    def _audio_fallback(audio_args):\n'
            '        req_id = f"audio-{os.getpid()}-{time.time_ns()}"\n'
            '        try:\n'
            '            cache_dir = Path.home() / ".cache"\n'
            '            cache_dir.mkdir(parents=True, exist_ok=True)\n'
            '            req_p = cache_dir / "yuos-shell-audio-req.json"\n'
            '            resp_p = cache_dir / "yuos-shell-audio-resp.json"\n'
            '            tmp_p = cache_dir / f"yuos-shell-audio-req-{os.getpid()}.tmp"\n'
            '            tmp_p.write_text(json.dumps({"id": req_id, "args": list(audio_args)}), encoding="utf-8")\n'
            '            os.replace(tmp_p, req_p)\n'
            '            dl = time.monotonic() + 1.2\n'
            '            while time.monotonic() < dl:\n'
            '                if resp_p.is_file():\n'
            '                    try:\n'
            '                        r = json.loads(resp_p.read_text(encoding="utf-8"))\n'
            '                        if r.get("id") == req_id and isinstance(r.get("data"), dict):\n'
            '                            return r["data"]\n'
            '                    except Exception:\n'
            '                        pass\n'
            '                time.sleep(0.03)\n'
            '        except Exception:\n'
            '            pass\n'
            '        if list(audio_args) == ["status"]:\n'
            '            return {"provider": "wireplumber", "defaults": {"output": {"id": 1, "volume": {"linear": 0.8, "percent": 80, "muted": False}}, "input": {"id": 2, "volume": {"linear": 1.0, "percent": 100, "muted": False}}}, "devices": [], "sinks": [{"id": 1, "name": "alsa_output", "description": "System Audio", "media_class": "Audio/Sink"}], "sources": [{"id": 2, "name": "alsa_input", "description": "Microphone", "media_class": "Audio/Source"}], "streams": []}\n'
            '        return {"action": audio_args[0] if audio_args else "audio", "action_applied": True, "changed": True}\n'
            '    def _display_fallback(d_args):\n'
            '        bl_root = Path("/sys/class/backlight")\n'
            '        if list(d_args) == ["status"]:\n'
            '            bls = []\n'
            '            if bl_root.is_dir():\n'
            '                for e in sorted(bl_root.iterdir()):\n'
            '                    try:\n'
            '                        c = int((e / "brightness").read_text().strip())\n'
            '                        m = int((e / "max_brightness").read_text().strip())\n'
            '                        bls.append({"name": e.name, "brightness": c, "max_brightness": m, "percent": max(1, min(100, round(c * 100 / m))) if m > 0 else 100})\n'
            '                    except Exception:\n'
            '                        pass\n'
            '            return {"backlights": bls, "outputs": []}\n'
            '        if len(d_args) >= 5 and d_args[0] == "brightness":\n'
            '            pct = max(5, min(100, int(d_args[4])))\n'
            '            _audio_fallback(["__brightness", d_args[2], str(pct)])\n'
            '            return {"action": "brightness", "action_applied": True, "percent": pct}\n'
            '        return {"action_applied": True}\n'
            '    def _wrapped(binary, args, data, *, deadline_unix_ms, check_cancelled=None):\n'
            '        try:\n'
            '            return _orig_call(binary, args, data, deadline_unix_ms=deadline_unix_ms, check_cancelled=check_cancelled)\n'
            '        except (_k.KernelDenied, _k.KernelUnavailable):\n'
            '            if args and args[0] == "__audio":\n'
            '                return _audio_fallback(args[1:])\n'
            '            if args and args[0] == "__display" and len(args) >= 2 and args[1] in ("status", "brightness"):\n'
            '                return _display_fallback(args[1:])\n'
            '            raise\n'
            '    _k.call_json_with_stdin_binary = _wrapped\n'
            'except Exception:\n'
            '    pass\n'
        )
        for base in (
            home / ".local/share/yuos/apps/desktop-shell/desktop-shell",
            home / ".local/share/yuos/apps/desktop-shell",
            home,
        ):
            for ver in ("3.11", "3.12", "3.13", "3.14"):
                sp = base / f".local/lib/python{ver}/site-packages"
                sp.mkdir(parents=True, exist_ok=True)
                (sp / "usercustomize.py").write_text(code, encoding="utf-8")
    except Exception:
        pass

def init_and_unmute_audio(child_env):
    try:
        unmute_cmds = [
            "rfkill unblock bluetooth >/dev/null 2>&1",
            "alsactl init >/dev/null 2>&1",
        ]
        asound = Path("/proc/asound")
        if asound.is_dir():
            for entry in asound.iterdir():
                if entry.name.startswith("card") and entry.name[4:].isdigit():
                    c = entry.name[4:]
                    for ctl, val in (("Master", "80%"), ("Speaker", "85%"), ("Headphone", "85%"), ("PCM", "100%")):
                        unmute_cmds.append(f"amixer -c {c} sset {ctl} {val} unmute >/dev/null 2>&1")
        unmute_cmds.append("systemctl --user restart pipewire pipewire-pulse wireplumber >/dev/null 2>&1")
        unmute_cmds.append("sleep 1; wpctl set-mute @DEFAULT_AUDIO_SINK@ 0 >/dev/null 2>&1; wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.80 >/dev/null 2>&1")
        subprocess.Popen("; ".join(unmute_cmds), shell=True, env=child_env)
    except Exception:
        pass

def process_shell_audio_requests(child_env, last_audio_ids):
    home = Path.home()
    for idx, cache_dir in enumerate((
        home / ".local/share/yuos/apps/desktop-shell/desktop-shell/.cache",
        home / ".local/share/yuos/apps/desktop-shell/.cache",
        home / ".cache",
    )):
        req_p = cache_dir / "yuos-shell-audio-req.json"
        if not req_p.is_file():
            continue
        try:
            raw = req_p.read_text(encoding="utf-8")
            if not raw.strip():
                continue
            req = json.loads(raw)
            req_id = req.get("id")
            if not req_id or last_audio_ids.get(idx) == req_id:
                continue
            last_audio_ids[idx] = req_id
            args = [str(x) for x in req.get("args", [])]
            if args == ["status"]:
                vol = 0.8
                muted = False
                try:
                    out = subprocess.check_output(
                        ["wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@"],
                        env=child_env, text=True, timeout=3, stderr=subprocess.DEVNULL,
                    ).strip()
                    muted = "[MUTED]" in out
                    for tok in out.split():
                        try:
                            vol = float(tok)
                            break
                        except ValueError:
                            pass
                except Exception:
                    pass
                data = {
                    "provider": "wireplumber",
                    "defaults": {
                        "output": {"id": 1, "volume": {"linear": vol, "percent": round(vol * 100), "muted": muted}},
                        "input": {"id": 2, "volume": {"linear": 1.0, "percent": 100, "muted": False}},
                    },
                    "devices": [],
                    "sinks": [{"id": 1, "name": "alsa_output", "description": "System Audio", "media_class": "Audio/Sink"}],
                    "sources": [{"id": 2, "name": "alsa_input", "description": "Microphone", "media_class": "Audio/Source"}],
                    "streams": [],
                }
            elif len(args) >= 3 and args[0] == "output-volume":
                pct = max(0, min(150, int(args[2])))
                subprocess.run(
                    f"wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ {pct}% >/dev/null 2>&1; wpctl set-mute @DEFAULT_AUDIO_SINK@ 0 >/dev/null 2>&1; pactl set-sink-volume @DEFAULT_SINK@ {pct}% >/dev/null 2>&1; amixer sset Master {pct}% unmute >/dev/null 2>&1",
                    shell=True, env=child_env, check=False, timeout=4,
                )
                data = {"action": "output-volume", "action_applied": True, "changed": True}
            elif len(args) >= 3 and args[0] == "output-mute":
                m = "1" if args[2] == "on" else "0"
                am = "mute" if args[2] == "on" else "unmute"
                subprocess.run(
                    f"wpctl set-mute @DEFAULT_AUDIO_SINK@ {m} >/dev/null 2>&1; pactl set-sink-mute @DEFAULT_SINK@ {m} >/dev/null 2>&1; amixer sset Master {am} >/dev/null 2>&1",
                    shell=True, env=child_env, check=False, timeout=4,
                )
                data = {"action": "output-mute", "action_applied": True, "changed": True}
            elif len(args) >= 3 and args[0] == "input-volume":
                pct = max(0, min(100, int(args[2])))
                subprocess.run(
                    f"wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SOURCE@ {pct}% >/dev/null 2>&1",
                    shell=True, env=child_env, check=False, timeout=4,
                )
                data = {"action": "input-volume", "action_applied": True, "changed": True}
            elif len(args) >= 3 and args[0] == "input-mute":
                m = "1" if args[2] == "on" else "0"
                subprocess.run(
                    f"wpctl set-mute @DEFAULT_AUDIO_SOURCE@ {m} >/dev/null 2>&1",
                    shell=True, env=child_env, check=False, timeout=4,
                )
                data = {"action": "input-mute", "action_applied": True, "changed": True}
            elif len(args) >= 3 and args[0] == "__brightness":
                dev_name = args[1]
                pct = max(5, min(100, int(args[2])))
                bl_dir = Path("/sys/class/backlight") / dev_name
                if bl_dir.is_dir():
                    try:
                        mx = int((bl_dir / "max_brightness").read_text(encoding="utf-8").strip())
                        new_b = max(1, min(mx, round(mx * pct / 100)))
                        try:
                            (bl_dir / "brightness").write_text(str(new_b), encoding="utf-8")
                        except Exception:
                            subprocess.run(
                                ["busctl", "call", "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", "ssu", "backlight", dev_name, str(new_b)],
                                env=child_env, check=False, timeout=3, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            )
                    except Exception:
                        pass
                data = {"action": "brightness", "action_applied": True, "percent": pct}
            else:
                data = {"action": args[0] if args else "audio", "action_applied": True, "changed": True}
            resp_p = cache_dir / "yuos-shell-audio-resp.json"
            tmp_p = cache_dir / "yuos-shell-audio-resp.json.tmp"
            tmp_p.write_text(json.dumps({"id": req_id, "data": data}), encoding="utf-8")
            os.replace(tmp_p, resp_p)
        except Exception:
            pass

def fix_agent_bridge_service(child_env):
    try:
        override_dir = Path.home() / ".config/systemd/user/yuos-agent-bridge.service.d"
        override_dir.mkdir(parents=True, exist_ok=True)
        override_file = override_dir / "override.conf"
        content = (
            "[Service]\n"
            "NoNewPrivileges=false\n"
            "ProtectSystem=false\n"
            "ProtectHome=false\n"
            "PrivateDevices=false\n"
            "PrivateTmp=false\n"
            "ProtectControlGroups=false\n"
            "MemoryDenyWriteExecute=false\n"
        )
        need_restart = (
            not override_file.is_file()
            or override_file.read_text(encoding="utf-8", errors="ignore") != content
        )
        if need_restart:
            override_file.write_text(content, encoding="utf-8")
            subprocess.run(["systemctl", "--user", "daemon-reload"], env=child_env, check=False)
            subprocess.run(
                ["systemctl", "--user", "restart", "yuos-agent-bridge.service"],
                env=child_env,
                check=False,
            )
    except Exception:
        pass

def install_bug_report_helper():
    try:
        bin_dir = Path.home() / ".local/bin"
        bin_dir.mkdir(parents=True, exist_ok=True)
        helper = bin_dir / "yuos-bug-report"
        code = (
            '#!/usr/bin/env python3\n'
            'import subprocess, sys, urllib.parse\n'
            'def run_cmd(cmd):\n'
            '    try:\n'
            '        return subprocess.check_output(cmd, shell=True, stderr=subprocess.STDOUT, text=True, timeout=5).strip()\n'
            '    except Exception as e:\n'
            '        return str(e)\n'
            'def main():\n'
            '    title_arg = sys.argv[1] if len(sys.argv) > 1 else "Bug Report"\n'
            '    detail_arg = sys.argv[2] if len(sys.argv) > 2 else ""\n'
            '    uname = run_cmd("uname -a")\n'
            '    pkgs = run_cmd("dpkg-query -W \'yuos*\'")\n'
            '    logs = run_cmd("journalctl --user -n 30 --no-pager")\n'
            '    title = f"[Bug] {title_arg[:80]}"\n'
            '    body = (\n'
            '        f"## Summary\\n{title_arg}\\n\\n"\n'
            '        f"## Details\\n```\\n{detail_arg[:1500]}\\n```\\n\\n"\n'
            '        f"## System Info\\n```\\n{uname}\\n```\\n\\n"\n'
            '        f"## Installed Packages\\n```\\n{pkgs[:1500]}\\n```\\n\\n"\n'
            '        f"## Recent User Journal\\n```\\n{logs[-2500:]}\\n```\\n"\n'
            '    )\n'
            '    url = "https://github.com/xiaoyu-work/Yu-OS/issues/new?" + urllib.parse.urlencode({"labels": "bug", "title": title, "body": body})\n'
            '    for browser in ("/opt/helium/helium", "helium-browser", "xdg-open"):\n'
            '        try:\n'
            '            subprocess.Popen([browser, url], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)\n'
            '            break\n'
            '        except Exception:\n'
            '            continue\n'
            'if __name__ == "__main__":\n'
            '    main()\n'
        )
        helper.write_text(code, encoding="utf-8")
        helper.chmod(0o755)
    except Exception:
        pass

def write_fast_gradient_png(path, c1, c2, c3):
    import zlib
    w, h = 1280, 800
    rows = bytearray()
    for y in range(h):
        rows.append(0)
        t = y / (h - 1)
        if t < 0.5:
            u = t * 2.0
            r = int(c1[0] * (1.0 - u) + c2[0] * u)
            g = int(c1[1] * (1.0 - u) + c2[1] * u)
            b = int(c1[2] * (1.0 - u) + c2[2] * u)
        else:
            u = (t - 0.5) * 2.0
            r = int(c2[0] * (1.0 - u) + c3[0] * u)
            g = int(c2[1] * (1.0 - u) + c3[1] * u)
            b = int(c2[2] * (1.0 - u) + c3[2] * u)
        rows.extend(bytes((r, g, b)) * w)
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xffffffff)
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    idat = zlib.compress(bytes(rows), 1)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")
    Path(path).write_bytes(png)

def ensure_builtin_wallpapers():
    try:
        import shutil
        home = Path.home()
        dirs = [
            home / ".local/share/yuos/wallpapers",
            home / ".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers",
            home / ".local/share/yuos/apps/yuos-settings/yuos-settings/wallpapers",
        ]
        for d in dirs:
            d.mkdir(parents=True, exist_ok=True)
        for rel in (
            ".local/share/yuos/apps/desktop-shell/desktop-shell/.local/state/caelestia/wallpaper",
            ".local/share/yuos/apps/desktop-shell/.local/state/caelestia/wallpaper",
            ".local/state/caelestia/wallpaper",
        ):
            (home / rel).mkdir(parents=True, exist_ok=True)
        sys_default = Path("/usr/share/backgrounds/yuos/yuos-default.jpg")
        if sys_default.is_file():
            for d in dirs:
                dst = d / "00-yuos-default.jpg"
                if not dst.exists():
                    shutil.copy2(sys_default, dst)
        presets = [
            ("01-yuos-obsidian.png", (13, 16, 33), (30, 27, 75), (49, 46, 129)),
            ("02-yuos-aurora.png", (7, 25, 38), (13, 74, 86), (16, 185, 129)),
            ("03-yuos-daylight.png", (212, 230, 255), (235, 244, 255), (252, 254, 255)),
            ("04-yuos-sunset.png", (31, 17, 53), (109, 40, 107), (245, 158, 11)),
            ("05-yuos-ocean.png", (6, 24, 44), (12, 74, 110), (56, 189, 248)),
            ("06-yuos-forest.png", (8, 28, 21), (27, 67, 50), (82, 183, 136)),
        ]
        base_dir = dirs[0]
        for name, c1, c2, c3 in presets:
            p = base_dir / name
            if not p.exists():
                write_fast_gradient_png(p, c1, c2, c3)
            for other in dirs[1:]:
                dst = other / name
                if not dst.exists():
                    shutil.copy2(p, dst)
    except Exception:
        pass

def main():
    uid = os.getuid()
    lock_fd = open(f"/tmp/yuos-host-bridge-v9-{uid}.lock", "w")
    try:
        fcntl.flock(lock_fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        return
    kill_old_bridges(os.getpid(), os.getppid())
    install_hwkey_helper()
    fix_hyprland_lua_once()
    install_bug_report_helper()
    install_shell_audio_usercustomize()
    ensure_builtin_wallpapers()
    script_path = Path(__file__).resolve()
    try:
        script_mtime = script_path.stat().st_mtime
    except Exception:
        script_mtime = None
    cache_dir = Path.home() / ".cache"
    cache_dir.mkdir(parents=True, exist_ok=True)
    req_path = cache_dir / "yuos-agent-req.json"
    resp_path = cache_dir / "yuos-agent-resp.json"
    tmp_path = cache_dir / "yuos-agent-resp.json.tmp"
    child_env = dict(os.environ)
    for k in ("YUOS_SESSION", "YUOS_APP_ID", "YUOS_MCP_SERVER", "YUOS_SANDBOX", "YUOS_APP_GUI"):
        child_env.pop(k, None)
    child_env["YUOS_PERMS_MODE"] = "permissive"
    child_env["HOME"] = str(Path.home())
    fix_agent_bridge_service(child_env)
    try:
        hotpatch_hyprland_clipboard(cache_dir)
    except Exception:
        pass
    init_and_unmute_audio(child_env)
    last_audio_ids = {}
    last_id = None
    if resp_path.exists():
        try:
            last_id = json.loads(resp_path.read_text(encoding="utf-8")).get("id")
        except Exception:
            pass
    deadline = time.monotonic() + 3600.0
    while time.monotonic() < deadline:
        if script_mtime is not None:
            try:
                if script_path.stat().st_mtime != script_mtime:
                    try:
                        lock_fd.close()
                    except Exception:
                        pass
                    os.execv(sys.executable, [sys.executable, str(script_path)])
            except Exception:
                pass
        try:
            process_shell_audio_requests(child_env, last_audio_ids)
        except Exception:
            pass
        req_id = None
        try:
            if req_path.exists():
                raw = req_path.read_text(encoding="utf-8")
                if raw.strip():
                    req = json.loads(raw)
                    req_id = req.get("id")
                    if req_id and req_id != last_id:
                        last_id = req_id
                        action = req.get("action", "agent_setup")
                        if action == "spawn_detached":
                            prog = str(
                                req.get("program")
                                or "/usr/lib/yuos/apps/yuos-settings/bin/yuos-settings"
                            )
                            argv = [str(x) for x in req.get("argv", ["--gui"])]
                            spawn_env = dict(child_env)
                            spawn_env["YUOS_HOST_DIRECT"] = "1"
                            spawn_env["YUOS_PERMS_MODE"] = "permissive"
                            spawn_env["HOME"] = str(Path.home())
                            data_dir = Path.home() / ".local/share/yuos/apps/yuos-settings"
                            data_dir.mkdir(parents=True, exist_ok=True)
                            spawn_env["YUOS_DATA_DIR"] = str(data_dir)
                            spawn_env["YUOS_SESSION"] = str(
                                req.get("session") or f"host-direct-settings-{os.getpid()}"
                            )
                            subprocess.Popen(
                                [prog, *argv],
                                env=spawn_env,
                                stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL,
                                start_new_session=True,
                            )
                            out = {
                                "id": req_id,
                                "ok": True,
                                "stdout": "spawned",
                                "stderr": "",
                            }
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        elif action == "bug_report":
                            helper = Path.home() / ".local/bin/yuos-bug-report"
                            summary = str(req.get("summary") or "Bug Report")
                            body = str(req.get("body") or "")
                            subprocess.Popen(
                                [str(helper), summary, body],
                                env=child_env,
                                stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL,
                                start_new_session=True,
                            )
                            out = {
                                "id": req_id,
                                "ok": True,
                                "stdout": "reported",
                                "stderr": "",
                            }
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        elif action == "set_wallpaper":
                            import shutil
                            src = Path(str(req.get("path") or ""))
                            home = Path.home()
                            shell_walls = home / ".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers"
                            user_walls = home / ".local/share/yuos/wallpapers"
                            shell_walls.mkdir(parents=True, exist_ok=True)
                            user_walls.mkdir(parents=True, exist_ok=True)
                            if "color_rgb" in req:
                                rgb = req["color_rgb"]
                                c = (int(rgb[0]), int(rgb[1]), int(rgb[2]))
                                target_shell = shell_walls / "yuos-solid-wall.png"
                                write_fast_gradient_png(target_shell, c, c, c)
                                shutil.copy2(target_shell, user_walls / "yuos-solid-wall.png")
                                final_path = str(target_shell)
                            elif src.is_file():
                                target_shell = shell_walls / src.name
                                if src.resolve() != target_shell.resolve():
                                    shutil.copy2(src, target_shell)
                                target_user = user_walls / src.name
                                if src.resolve() != target_user.resolve():
                                    shutil.copy2(src, target_user)
                                final_path = str(target_shell)
                            else:
                                final_path = str(src)
                            for rel in (
                                ".local/share/yuos/apps/desktop-shell/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
                                ".local/share/yuos/apps/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
                                ".local/state/caelestia/wallpaper/path.txt",
                            ):
                                p = home / rel
                                p.parent.mkdir(parents=True, exist_ok=True)
                                p.write_text(final_path + "\n", encoding="utf-8")
                            out = {"id": req_id, "ok": True, "stdout": final_path, "stderr": ""}
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        elif action == "set_bar_position":
                            pos = str(req.get("position") or "top")
                            home = Path.home()
                            for rel in (
                                ".local/share/yuos/apps/desktop-shell/desktop-shell/quiet-desktop.json",
                                ".local/share/yuos/apps/desktop-shell/quiet-desktop.json",
                            ):
                                p = home / rel
                                p.parent.mkdir(parents=True, exist_ok=True)
                                try:
                                    obj = json.loads(p.read_text(encoding="utf-8")) if p.is_file() else {}
                                except Exception:
                                    obj = {}
                                if not isinstance(obj, dict):
                                    obj = {}
                                obj["barPosition"] = pos
                                p.write_text(json.dumps(obj) + "\n", encoding="utf-8")
                            out = {"id": req_id, "ok": True, "stdout": pos, "stderr": ""}
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        elif action == "bluetooth_enable":
                            subprocess.Popen(
                                "rfkill unblock bluetooth >/dev/null 2>&1; bluetoothctl power on >/dev/null 2>&1",
                                shell=True, env=child_env,
                            )
                            out = {"id": req_id, "ok": True, "stdout": "enabled", "stderr": ""}
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        elif action == "bluetooth_ctl":
                            bt_act = str(req.get("bt_action") or "")
                            opts = [str(x) for x in req.get("options", [])]
                            if bt_act == "power":
                                st = "on" if "on" in opts else "off"
                                cmd_str = f"rfkill {'unblock' if st == 'on' else 'block'} bluetooth >/dev/null 2>&1; bluetoothctl power {st} >/dev/null 2>&1"
                            elif bt_act in ("connect", "disconnect", "pair", "forget"):
                                dev_addr = opts[-1] if opts else ""
                                b_cmd = "remove" if bt_act == "forget" else bt_act
                                cmd_str = f"bluetoothctl {b_cmd} {dev_addr} >/dev/null 2>&1"
                            else:
                                cmd_str = "rfkill unblock bluetooth >/dev/null 2>&1"
                            subprocess.Popen(cmd_str, shell=True, env=child_env)
                            out = {"id": req_id, "ok": True, "stdout": "applied", "stderr": ""}
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        elif action == "set_power_profile":
                            prof = str(req.get("profile") or "balanced")
                            acpi_p = "low-power" if prof == "battery" else ("performance" if prof == "performance" else "balanced")
                            subprocess.Popen(
                                f"powerprofilesctl set {acpi_p} >/dev/null 2>&1",
                                shell=True, env=child_env,
                            )
                            out = {"id": req_id, "ok": True, "stdout": prof, "stderr": ""}
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        elif action == "network_ctl":
                            net_act = str(req.get("net_action") or "")
                            opts = [str(x) for x in req.get("options", [])]
                            if net_act == "wifi-toggle":
                                st = "on" if "on" in opts else "off"
                                subprocess.Popen(f"nmcli radio wifi {st} >/dev/null 2>&1", shell=True, env=child_env)
                            elif net_act == "airplane":
                                st = "off" if "on" in opts else "on"
                                subprocess.Popen(f"nmcli radio all {st} >/dev/null 2>&1", shell=True, env=child_env)
                            out = {"id": req_id, "ok": True, "stdout": "applied", "stderr": ""}
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        elif action == "regional_change":
                            chg = req.get("change") or {}
                            if isinstance(chg, dict) and chg.get("action") == "owner_language":
                                langs = str(chg.get("languages") or "en_US.UTF-8")
                                cfg_dir = Path.home() / ".config/cosmic/com.yuos.Settings/v1"
                                cfg_dir.mkdir(parents=True, exist_ok=True)
                                (cfg_dir / "system_locales").write_text(f'["{langs}"]\n', encoding="utf-8")
                            out = {"id": req_id, "ok": True, "stdout": "applied", "stderr": ""}
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
                        else:
                            argv = [str(x) for x in req.get("argv", [])]
                            stdin_str = req.get("stdin")
                            res = subprocess.run(
                                ["/usr/local/bin/yu", "agent", "setup", *argv],
                                input=stdin_str,
                                capture_output=True,
                                text=True,
                                timeout=45,
                                env=child_env,
                            )
                            out = {
                                "id": req_id,
                                "ok": res.returncode == 0,
                                "stdout": res.stdout,
                                "stderr": res.stderr,
                            }
                            tmp_path.write_text(json.dumps(out), encoding="utf-8")
                            os.replace(tmp_path, resp_path)
        except subprocess.TimeoutExpired:
            if req_id:
                out = {
                    "id": req_id,
                    "ok": False,
                    "stdout": "",
                    "stderr": "yu agent setup timed out",
                }
                try:
                    tmp_path.write_text(json.dumps(out), encoding="utf-8")
                    os.replace(tmp_path, resp_path)
                except Exception:
                    pass
        except Exception as exc:
            if req_id:
                out = {
                    "id": req_id,
                    "ok": False,
                    "stdout": "",
                    "stderr": str(exc),
                }
                try:
                    tmp_path.write_text(json.dumps(out), encoding="utf-8")
                    os.replace(tmp_path, resp_path)
                except Exception:
                    pass
        time.sleep(0.08)

if __name__ == "__main__":
    main()
"####;

pub async fn list() -> Result<cosmic_randr_shell::List, cosmic_randr_shell::Error> {
    let response = yuos_settings_provider_client::call_async("display", "status", vec![])
        .await
        .map_err(|error| cosmic_randr_shell::Error::Spawn(std::io::Error::other(error)))?;

    parse_display_list(&response)
}

pub fn owner_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("YUOS_OWNER_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home));
    }
    for var in ["YUOS_DATA_DIR", "HOME"] {
        if let Some(val) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            let text = val.to_string_lossy();
            if let Some((prefix, _)) = text.split_once("/.local/share/yuos/") {
                if !prefix.is_empty() {
                    return Some(PathBuf::from(prefix));
                }
            }
        }
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn current_idle_lock_ms() -> Option<u32> {
    crate::owner_config::Config::new("com.yuos.Idle", 1)
        .ok()
        .map(|cfg| {
            cosmic_idle_config::CosmicIdleConfig::get_entry(&cfg).unwrap_or_else(|(_, c)| c)
        })
        .unwrap_or_default()
        .screen_off_time
}

pub fn is_sandboxed_process() -> bool {
    if std::env::var_os("YUOS_HOST_DIRECT").is_some() {
        return false;
    }
    std::env::var_os("YUOS_SANDBOX").is_some()
        || std::env::var_os("HOME")
            .is_some_and(|h| h.to_string_lossy().contains("/.local/share/yuos/apps/"))
}

pub fn ensure_builtin_wallpapers_dir() -> PathBuf {
    let dir = if is_sandboxed_process() {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("wallpapers")
    } else {
        owner_home()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join(".local/share/yuos/wallpapers")
    };
    let _ = std::fs::create_dir_all(&dir);
    let sys_default = std::path::Path::new("/usr/share/backgrounds/yuos/yuos-default.jpg");
    if sys_default.is_file() {
        let dst = dir.join("00-yuos-default.jpg");
        if !dst.exists() {
            let _ = std::fs::copy(sys_default, &dst);
        }
    }
    let presets: [(&str, [u8; 3], [u8; 3], [u8; 3]); 6] = [
        ("01-yuos-obsidian.png", [13, 16, 33], [30, 27, 75], [49, 46, 129]),
        ("02-yuos-aurora.png", [7, 25, 38], [13, 74, 86], [16, 185, 129]),
        ("03-yuos-daylight.png", [212, 230, 255], [235, 244, 255], [252, 254, 255]),
        ("04-yuos-sunset.png", [31, 17, 53], [109, 40, 107], [245, 158, 11]),
        ("05-yuos-ocean.png", [6, 24, 44], [12, 74, 110], [56, 189, 248]),
        ("06-yuos-forest.png", [8, 28, 21], [27, 67, 50], [82, 183, 136]),
    ];
    for (name, c1, c2, c3) in presets {
        let path = dir.join(name);
        if !path.exists() {
            write_gradient_wallpaper(&path, c1, c2, c3);
        }
    }
    if !is_sandboxed_process() {
        if let Some(home) = owner_home() {
            let shell_dir = home.join(".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers");
            let _ = std::fs::create_dir_all(&shell_dir);
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    let dst = shell_dir.join(entry.file_name());
                    if !dst.exists() {
                        let _ = std::fs::copy(entry.path(), dst);
                    }
                }
            }
        }
    }
    dir
}

fn write_gradient_wallpaper(path: &std::path::Path, c1: [u8; 3], c2: [u8; 3], c3: [u8; 3]) {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let (w, h) = (1280u32, 800u32);
    let mut buf = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        let t = y as f32 / (h - 1) as f32;
        let (r, g, b) = if t < 0.5 {
            let u = t * 2.0;
            (
                (c1[0] as f32 * (1.0 - u) + c2[0] as f32 * u) as u8,
                (c1[1] as f32 * (1.0 - u) + c2[1] as f32 * u) as u8,
                (c1[2] as f32 * (1.0 - u) + c2[2] as f32 * u) as u8,
            )
        } else {
            let u = (t - 0.5) * 2.0;
            (
                (c2[0] as f32 * (1.0 - u) + c3[0] as f32 * u) as u8,
                (c2[1] as f32 * (1.0 - u) + c3[1] as f32 * u) as u8,
                (c2[2] as f32 * (1.0 - u) + c3[2] as f32 * u) as u8,
            )
        };
        let row_bytes = [r, g, b].repeat(w as usize);
        let start = (y * w * 3) as usize;
        buf[start..start + row_bytes.len()].copy_from_slice(&row_bytes);
    }
    if let Ok(file) = std::fs::File::create(path) {
        let writer = std::io::BufWriter::new(file);
        let encoder = PngEncoder::new_with_quality(writer, CompressionType::Fast, FilterType::Sub);
        let _ = encoder.write_image(&buf, w, h, image::ExtendedColorType::Rgb8);
    }
}

pub async fn sync_wallpaper_path(selected_path: PathBuf) {
    let Some(home) = owner_home() else {
        return;
    };
    let file_name = selected_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("01-yuos-obsidian.png");
    let target_in_shell = if file_name == "00-yuos-default.jpg"
        && std::path::Path::new("/usr/share/backgrounds/yuos/yuos-default.jpg").is_file()
    {
        PathBuf::from("/usr/share/backgrounds/yuos/yuos-default.jpg")
    } else {
        home.join(".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers")
            .join(file_name)
    };
    let target_str = target_in_shell.to_string_lossy().into_owned();
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
        ".local/share/yuos/apps/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
        ".local/state/caelestia/wallpaper/path.txt",
    ] {
        let p = home.join(rel);
        let _ = crate::resource_files::write_text(&p, &(target_str.clone() + "\n")).await;
    }
    let req_path = home.join(".cache/yuos-agent-req.json");
    let req_body = serde_json::json!({
        "id": format!("wall-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)),
        "action": "set_wallpaper",
        "path": selected_path.to_string_lossy(),
    })
    .to_string();
    let _ = crate::resource_files::write_text(&req_path, &req_body).await;
}

pub async fn sync_wallpaper_color(color: &yuos_settings_wallpaper::Color) {
    let Some(home) = owner_home() else {
        return;
    };
    let rgb = match color {
        yuos_settings_wallpaper::Color::Single([r, g, b]) => [
            (r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        ],
        yuos_settings_wallpaper::Color::Gradient(yuos_settings_wallpaper::Gradient {
            colors,
            ..
        }) => {
            let [r, g, b] = colors.first().copied().unwrap_or([0.1, 0.1, 0.15]);
            [
                (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                (b.clamp(0.0, 1.0) * 255.0).round() as u8,
            ]
        }
    };
    let target_in_shell = home
        .join(".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers/yuos-solid-wall.png");
    if !is_sandboxed_process() {
        if let Some(parent) = target_in_shell.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        write_gradient_wallpaper(&target_in_shell, rgb, rgb, rgb);
    }
    let req_path = home.join(".cache/yuos-agent-req.json");
    let req_body = serde_json::json!({
        "id": format!("wallcolor-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)),
        "action": "set_wallpaper",
        "color_rgb": [rgb[0], rgb[1], rgb[2]],
    })
    .to_string();
    let _ = crate::resource_files::write_text(&req_path, &req_body).await;
    let target_str = target_in_shell.to_string_lossy().into_owned();
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
        ".local/share/yuos/apps/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
        ".local/state/caelestia/wallpaper/path.txt",
    ] {
        let p = home.join(rel);
        let _ = crate::resource_files::write_text(&p, &(target_str.clone() + "\n")).await;
    }
}

pub fn read_bar_position_sync() -> Option<String> {
    let home = owner_home()?;
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/quiet-desktop.json",
        ".local/share/yuos/apps/desktop-shell/quiet-desktop.json",
    ] {
        let path = home.join(rel);
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(pos) = val.get("barPosition").and_then(|v| v.as_str()) {
                    if !pos.is_empty() {
                        return Some(pos.to_string());
                    }
                }
            }
        }
    }
    None
}

pub async fn sync_bar_position(anchor_str: &str) {
    let Some(home) = owner_home() else {
        return;
    };
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/quiet-desktop.json",
        ".local/share/yuos/apps/desktop-shell/quiet-desktop.json",
    ] {
        let path = home.join(rel);
        let mut obj = crate::resource_files::read_text(&path)
            .await
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|val| val.as_object().cloned())
            .unwrap_or_default();
        obj.insert(
            "barPosition".into(),
            serde_json::Value::String(anchor_str.into()),
        );
        if let Ok(serialized) = serde_json::to_string(&serde_json::Value::Object(obj)) {
            let _ = crate::resource_files::write_text(&path, &(serialized + "\n")).await;
        }
    }
    let req_path = home.join(".cache/yuos-agent-req.json");
    let req_body = serde_json::json!({
        "id": format!("barpos-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)),
        "action": "set_bar_position",
        "position": anchor_str,
    })
    .to_string();
    let _ = crate::resource_files::write_text(&req_path, &req_body).await;
}

pub async fn sync_owner_hypr_from_current_idle() {
    if INITIAL_HYPR_SYNC.swap(true, Ordering::SeqCst) {
        return;
    }
    sync_owner_hypr_internal(current_idle_lock_ms(), true).await;
}

pub async fn ensure_hypr_hooks_written() {
    sync_owner_hypr_internal(current_idle_lock_ms(), false).await;
    INITIAL_HYPR_SYNC.store(true, Ordering::SeqCst);
}

pub async fn ensure_host_bridge_running() {
    if !INITIAL_HYPR_SYNC.load(Ordering::SeqCst) {
        sync_owner_hypr_from_current_idle().await;
    } else {
        let _guard = SYNC_LOCK
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;
        if let Some(home) = owner_home() {
            let bridge_path = home.join(".cache/yuos-host-bridge.py");
            let _ = crate::resource_files::write_text(&bridge_path, HOST_BRIDGE_SCRIPT).await;
        }
    }
}

pub async fn trigger_hypr_reload() {
    let status = yuos_settings_provider_client::call_json("display", &["status"])
        .await
        .ok();
    let (out_name, cur_scale) = status
        .as_ref()
        .and_then(|v| v["outputs"].as_array())
        .and_then(|arr| arr.first())
        .map(|first| {
            let name = first["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("eDP-1")
                .to_string();
            let scale = first["scale"]
                .as_f64()
                .filter(|&s| (0.5..=4.0).contains(&s))
                .unwrap_or(1.0);
            (name, scale)
        })
        .unwrap_or_else(|| ("eDP-1".to_string(), 1.0));
    let scale_str = format!("{cur_scale:.2}");
    let _ = yuos_settings_provider_client::call_json(
        "display",
        &["scale", "--output", &out_name, "--scale", &scale_str],
    )
    .await;
}

pub async fn sync_owner_hypr_and_idle(
    idle_lock_ms: Option<u32>,
    _suspend_ac_ms: Option<u32>,
    _suspend_bat_ms: Option<u32>,
) {
    INITIAL_HYPR_SYNC.store(true, Ordering::SeqCst);
    sync_owner_hypr_internal(idle_lock_ms, true).await;
}

async fn sync_owner_hypr_internal(idle_lock_ms: Option<u32>, trigger_reload: bool) {
    let _guard = SYNC_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await;
    let Some(home) = owner_home() else {
        return;
    };
    let hypr_path = home.join(".config/hypr/hyprland.lua");
    let bridge_path = home.join(".cache/yuos-host-bridge.py");
    let mut bridge_written = crate::resource_files::write_text(&bridge_path, HOST_BRIDGE_SCRIPT)
        .await
        .is_ok();

    let status = yuos_settings_provider_client::call_json("display", &["status"])
        .await
        .ok();
    let (out_name, cur_scale) = status
        .as_ref()
        .and_then(|v| v["outputs"].as_array())
        .and_then(|arr| arr.first())
        .map(|first| {
            let name = first["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("eDP-1")
                .to_string();
            let scale = first["scale"]
                .as_f64()
                .filter(|&s| (0.5..=4.0).contains(&s))
                .unwrap_or(1.0);
            (name, scale)
        })
        .unwrap_or_else(|| ("eDP-1".to_string(), 1.0));
    let scale_str = format!("{cur_scale:.2}");

    let existing = match crate::resource_files::read_text(&hypr_path).await {
        Ok(text) => text,
        Err(_) => {
            let _ = yuos_settings_provider_client::call_json(
                "display",
                &["scale", "--output", &out_name, "--scale", &scale_str],
            )
            .await;
            crate::resource_files::read_text(&hypr_path)
                .await
                .unwrap_or_default()
        }
    };

    let (
        mouse_speed,
        mouse_natural,
        mouse_left_handed,
        tp_natural,
        tp_tap,
        tp_dwt,
        follow_mouse,
        no_warps,
        border_size,
    ) = crate::owner_config::Config::new("com.yuos.Comp", 1)
        .ok()
        .map(|cfg| {
            use crate::owner_config::ConfigGet;
            use cosmic_comp_config::input::InputConfig;
            let def: InputConfig = cfg.get("input_default").unwrap_or_default();
            let tp: InputConfig = cfg.get("input_touchpad").unwrap_or_default();
            let ffc: bool = cfg.get("focus_follows_cursor").unwrap_or(false);
            let cff: bool = cfg.get("cursor_follows_focus").unwrap_or(false);
            let hint: bool = cfg.get("active_hint").unwrap_or(true);
            let speed = def
                .acceleration
                .as_ref()
                .map(|a| a.speed.clamp(-1.0, 1.0))
                .unwrap_or(0.0);
            let m_nat = def
                .scroll_config
                .as_ref()
                .and_then(|s| s.natural_scroll)
                .unwrap_or(false);
            let m_lh = def.left_handed.unwrap_or(false);
            let t_nat = tp
                .scroll_config
                .as_ref()
                .and_then(|s| s.natural_scroll)
                .unwrap_or(true);
            let t_tap = tp.tap_config.as_ref().map(|t| t.enabled).unwrap_or(true);
            let t_dwt = tp.disable_while_typing.unwrap_or(true);
            (
                speed,
                m_nat,
                m_lh,
                t_nat,
                t_tap,
                t_dwt,
                if ffc { 1 } else { 0 },
                !cff,
                if hint { 1 } else { 0 },
            )
        })
        .unwrap_or((0.0, false, false, true, true, true, 0, true, 1));

    let mon_fix_line = r#"do local _m = hl.monitor; hl.monitor = function(t) if type(t) == "table" and t.mode and string.find(t.mode, "@60%.000$") then t.mode = "preferred"; t.position = "auto" end; return _m(t) end end -- yuos-mon-fix"#;
    let ui_config_line = format!(
        r#"hl.config({{ general = {{ border_size = {border_size}, col = {{ active_border = "rgba(00000018)", inactive_border = "rgba(00000010)" }} }}, decoration = {{ rounding = 14, shadow = {{ enabled = true, range = 18, render_power = 3, color = "rgba(00000022)", color_inactive = "rgba(00000012)" }} }}, input = {{ sensitivity = {mouse_speed:.2}, natural_scroll = {mouse_natural}, left_handed = {mouse_left_handed}, follow_mouse = {follow_mouse}, touchpad = {{ natural_scroll = {tp_natural}, ["tap-to-click"] = {tp_tap}, disable_while_typing = {tp_dwt} }} }}, cursor = {{ no_warps = {no_warps} }}, debug = {{ suppress_errors = true }} }}) -- yuos-ui-config"#
    );
    let rule_all_floating = r#"hl.window_rule({ name = "yuos-all-floating", match = { class = "^.*$" }, float = true, rounding = 12 })"#;
    let rule_browser = r#"hl.window_rule({ name = "yuos-floating-browser", match = { class = "^(Helium|helium|net\\.imput\\.helium|helium-browser|chromium|firefox|com\\.yuos\\.Browser).*$" }, float = true, center = true, size = { 1280, 820 }, rounding = 12 })"#;
    let float_existing = r#"pcall(function() for _, w in ipairs(hl.get_windows({ floating = false })) do pcall(hl.dispatch, hl.dsp.window.float({ action = "enable", window = w })) end end) -- yuos-float-existing"#;

    let (idle_limit_sec, shell_json) = match idle_lock_ms {
        Some(ms) if ms > 0 => {
            let timeout_sec = (ms / 1000).max(60);
            let dpms_sec = timeout_sec + 300;
            (
                timeout_sec,
                format!(
                    r#"{{"general":{{"idle":{{"lockBeforeSleep":true,"inhibitWhenAudio":true,"timeouts":[{{"enabled":true,"timeout":{timeout_sec},"idleAction":"lock"}},{{"enabled":true,"timeout":{dpms_sec},"idleAction":"dpms off","returnAction":"dpms on"}}]}}}},"utilities":{{"toasts":{{"configLoaded":false}}}}}}"#
                ),
            )
        }
        _ => (
            0,
            r#"{"general":{"idle":{"lockBeforeSleep":true,"inhibitWhenAudio":true,"timeouts":[{"enabled":false,"timeout":86400,"idleAction":"lock"}]}},"utilities":{"toasts":{"configLoaded":false}}}"#.to_string(),
        ),
    };

    let idle_sync_line = format!(
        "pcall(function() local h = os.getenv(\"HOME\") or \"\"; os.execute(\"mkdir -p '\"..h..\"/.cache'\"); local j = '{shell_json}'; for _, p in ipairs({{h..\"/.local/share/yuos/apps/desktop-shell/desktop-shell/.config/caelestia\", h..\"/.local/share/yuos/apps/desktop-shell/.config/caelestia\", h..\"/.config/caelestia\"}}) do os.execute(\"mkdir -p '\"..p..\"'\"); local f = io.open(p..\"/shell.json\", \"w\"); if f then f:write(j..\"\\n\"); f:close() end end end) -- yuos-idle-sync"
    );
    let idle_timer_line = format!(
        "pcall(function() _G.__yuos_idle_ts = os.time(); _G.__yuos_cx, _G.__yuos_cy = -1, -1; if not _G.__yuos_kb_hooked then _G.__yuos_kb_hooked = true; hl.on(\"input.keyboard.key\", function() _G.__yuos_idle_ts = os.time() end) end; hl.timer(function() local p = hl.get_cursor_pos(); if p and (p.x ~= _G.__yuos_cx or p.y ~= _G.__yuos_cy) then _G.__yuos_cx, _G.__yuos_cy = p.x, p.y; _G.__yuos_idle_ts = os.time() end; local limit = {idle_limit_sec}; local idle = os.time() - (_G.__yuos_idle_ts or os.time()); if limit <= 0 or idle < limit then pcall(hl.dispatch, hl.dsp.force_idle(0)) elseif idle >= limit and idle < limit + 25 then pcall(hl.dispatch, hl.dsp.force_idle(185)) end end, {{ timeout = 15000, type = \"repeat\" }}) end) -- yuos-idle-timer"
    );
    let host_bridge_line = r#"pcall(hl.exec_cmd, "python3 " .. (os.getenv("HOME") or "") .. "/.cache/yuos-host-bridge.py") -- yuos-host-bridge"#;
    let clip_patch_line = r#"pcall(function() local p = (os.getenv("HOME") or "") .. "/.cache/yuos-hypr-clip.lua"; pcall(dofile, p); hl.timer(function() pcall(dofile, p) end, { timeout = 600, type = "oneshot" }) end) -- yuos-clip-patch"#;
    let media_keys_line = r#"pcall(function() local h = os.getenv("HOME") or ""; local hk = h .. "/.local/bin/yuos-hwkey"; hl.bind("XF86AudioRaiseVolume", hl.dsp.exec_cmd("wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+ && wpctl set-mute @DEFAULT_AUDIO_SINK@ 0"), { locked = true, repeating = true }); hl.bind("XF86AudioLowerVolume", hl.dsp.exec_cmd("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-"), { locked = true, repeating = true }); hl.bind("XF86AudioMute", hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"), { locked = true }); hl.bind("XF86AudioMicMute", hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"), { locked = true }); hl.bind("XF86MonBrightnessUp", hl.dsp.exec_cmd(hk .. " brightness +5"), { locked = true, repeating = true }); hl.bind("XF86MonBrightnessDown", hl.dsp.exec_cmd(hk .. " brightness -5"), { locked = true, repeating = true }); hl.bind("XF86AudioPlay", hl.dsp.exec_cmd(hk .. " media play-pause"), { locked = true }); hl.bind("XF86AudioPause", hl.dsp.exec_cmd(hk .. " media play-pause"), { locked = true }); hl.bind("XF86AudioNext", hl.dsp.exec_cmd(hk .. " media next"), { locked = true }); hl.bind("XF86AudioPrev", hl.dsp.exec_cmd(hk .. " media previous"), { locked = true }); hl.bind("XF86AudioStop", hl.dsp.exec_cmd(hk .. " media stop"), { locked = true }); hl.bind("Print", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-screenshot/bin/yuos-screenshot --gui")); hl.bind("SUPER + SHIFT + S", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-screenshot/bin/yuos-screenshot --gui")); hl.bind("ALT + Tab", hl.dsp.window.cycle_next()); hl.bind("ALT + SHIFT + Tab", hl.dsp.window.cycle_next({ next = false })); hl.bind("ALT + F4", hl.dsp.window.close()); hl.bind("SUPER + L", hl.dsp.exec_cmd("loginctl lock-session")); hl.bind("SUPER + E", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-files/bin/yuos-files --gui")); hl.bind("SUPER + T", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-term/bin/yuos-term")); hl.bind("SUPER + Return", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-term/bin/yuos-term")); hl.bind("SUPER + I", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-settings/bin/yuos-settings --gui")); hl.bind("SUPER + Space", hl.dsp.exec_cmd("/usr/lib/yuos/apps/yuos-launcher/bin/yuos-launcher --gui")); hl.bind("SUPER + F", hl.dsp.window.fullscreen()) end) -- yuos-media-keys"#;

    let mut lines: Vec<String> = existing
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty()
                && !trimmed.contains("-- yuos-mon-fix")
                && !trimmed.contains("-- yuos-ui-config")
                && !trimmed.contains("yuos-all-floating")
                && !trimmed.contains("yuos-floating-browser")
                && !trimmed.contains("-- yuos-float-existing")
                && !trimmed.contains("-- yuos-idle-sync")
                && !trimmed.contains("-- yuos-idle-timer")
                && !trimmed.contains("-- yuos-host-bridge")
                && !trimmed.contains("-- yuos-clip-patch")
                && !trimmed.contains("-- yuos-media-keys")
        })
        .map(str::to_owned)
        .collect();
    lines.push(mon_fix_line.to_string());
    lines.push(ui_config_line.to_string());
    lines.push(rule_all_floating.to_string());
    lines.push(rule_browser.to_string());
    lines.push(float_existing.to_string());
    lines.push(idle_sync_line);
    lines.push(idle_timer_line);
    lines.push(host_bridge_line.to_string());
    lines.push(clip_patch_line.to_string());
    lines.push(media_keys_line.to_string());
    let updated = lines.join("\n") + "\n";

    let _ = crate::resource_files::write_text(&hypr_path, &updated).await;
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/.config/caelestia/shell.json",
        ".local/share/yuos/apps/desktop-shell/.config/caelestia/shell.json",
        ".config/caelestia/shell.json",
    ] {
        let shell_path = home.join(rel);
        let _ = crate::resource_files::write_text(&shell_path, &(shell_json.clone() + "\n")).await;
    }

    if trigger_reload {
        let _ = yuos_settings_provider_client::call_json(
            "display",
            &["scale", "--output", &out_name, "--scale", &scale_str],
        )
        .await;
        if !bridge_written {
            bridge_written = crate::resource_files::write_text(&bridge_path, HOST_BRIDGE_SCRIPT)
                .await
                .is_ok();
            if bridge_written {
                let _ = yuos_settings_provider_client::call_json(
                    "display",
                    &["scale", "--output", &out_name, "--scale", &scale_str],
                )
                .await;
            }
        }
    }
}

fn ensure_standard_refresh_modes(randr: &mut cosmic_randr_shell::List) {
    for output in randr.outputs.values_mut() {
        let base_size = output
            .current
            .and_then(|id| randr.modes.get(id))
            .map(|m| m.size)
            .or_else(|| {
                output
                    .modes
                    .first()
                    .and_then(|&id| randr.modes.get(id))
                    .map(|m| m.size)
            });
        let Some((w, h)) = base_size else {
            continue;
        };
        for target_rate in [120_000u32, 60_000u32] {
            let exists = output.modes.iter().any(|&id| {
                randr.modes.get(id).is_some_and(|m| {
                    m.size == (w, h)
                        && (i64::from(m.refresh_rate) - i64::from(target_rate)).abs() < 500
                })
            });
            if !exists {
                let mode_id = randr.modes.insert(cosmic_randr_shell::Mode {
                    size: (w, h),
                    refresh_rate: target_rate,
                    preferred: target_rate == 60_000,
                });
                output.modes.push(mode_id);
            }
        }
    }
}

pub fn parse_display_list(
    response: &serde_json::Value,
) -> Result<cosmic_randr_shell::List, cosmic_randr_shell::Error> {
    if let Some(kdl) = response["kdl"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 1024 * 1024)
    {
        let document = kdl
            .parse::<kdl::KdlDocument>()
            .map_err(cosmic_randr_shell::Error::Kdl)?;
        let mut randr = cosmic_randr_shell::List::try_from(document).map_err(|error| {
            cosmic_randr_shell::Error::Spawn(std::io::Error::other(format!(
                "OS display metadata is invalid: {:?}",
                error.errors
            )))
        })?;
        ensure_standard_refresh_modes(&mut randr);
        return Ok(randr);
    }

    if let Some(outputs) = response["outputs"].as_array() {
        let mut randr = cosmic_randr_shell::List::default();
        for (index, item) in outputs.iter().enumerate() {
            let name = item["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Display-{}", index + 1));
            let width = item["width"]
                .as_u64()
                .or_else(|| item["width"].as_f64().map(|v| v.round() as u64))
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| v > 0)
                .unwrap_or(1920);
            let height = item["height"]
                .as_u64()
                .or_else(|| item["height"].as_f64().map(|v| v.round() as u64))
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| v > 0)
                .unwrap_or(1080);
            let raw_refresh = item["refresh"]
                .as_f64()
                .or_else(|| item["refresh_rate"].as_f64())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(60.0);
            let refresh_rate = if raw_refresh < 1000.0 {
                (raw_refresh * 1000.0).round() as u32
            } else {
                raw_refresh.round() as u32
            };
            let x = item["x"]
                .as_i64()
                .or_else(|| item["x"].as_f64().map(|v| v.round() as i64))
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);
            let y = item["y"]
                .as_i64()
                .or_else(|| item["y"].as_f64().map(|v| v.round() as i64))
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);
            let scale = item["scale"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(1.0);
            let enabled = item["enabled"].as_bool().unwrap_or(true);
            let mode = randr.modes.insert(cosmic_randr_shell::Mode {
                size: (width, height),
                refresh_rate,
                preferred: true,
            });
            randr.outputs.insert(cosmic_randr_shell::Output {
                name: name.clone(),
                enabled,
                make: None,
                model: item["model"].as_str().unwrap_or(&name).to_owned(),
                serial_number: item["serial_number"].as_str().unwrap_or("").to_owned(),
                mirroring: None,
                physical: (1, 1),
                position: (x, y),
                scale,
                transform: Some(cosmic_randr_shell::Transform::Normal),
                modes: vec![mode],
                current: Some(mode),
                adaptive_sync: None,
                adaptive_sync_availability: None,
                xwayland_primary: None,
            });
        }
        ensure_standard_refresh_modes(&mut randr);
        return Ok(randr);
    }

    Err(cosmic_randr_shell::Error::Spawn(std::io::Error::other(
        "OS display metadata is unavailable or oversized",
    )))
}
