"""Native GTK4/Libadwaita Email desktop window matching Yu OS app chrome."""

from __future__ import annotations

from datetime import datetime
import os
from pathlib import Path
import re
import sys
import threading
from typing import Any, Callable

_HERE = Path(__file__).resolve().parent
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
gi.require_version("Gdk", "4.0")
gi.require_version("GdkPixbuf", "2.0")

from gi.repository import Adw, Gdk, GdkPixbuf, Gio, GLib, Gtk, Pango  # noqa: E402

import ai_helpers  # noqa: E402
import transport  # noqa: E402

APP_ID = "com.yuos.Mail"

# Exact Lucide window control glyphs shared by Yu OS native apps.
_LUCIDE_MINIMIZE = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24">'
    '<path fill="{fg}" d="M5 11a1 1 0 1 0 0 2h14a1 1 0 1 0 0-2H5z"/></svg>'
)
_LUCIDE_MAXIMIZE = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24">'
    '<path fill="{fg}" fill-rule="evenodd" '
    'd="M7 4h10a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3zm0 2a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V7a1 1 0 0 0-1-1H7z"/></svg>'
)
_LUCIDE_RESTORE = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24">'
    '<path fill="{fg}" fill-rule="evenodd" '
    'd="M7 7h7a3 3 0 0 1 3 3v7a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3v-7a3 3 0 0 1 3-3zm0 2a1 1 0 0 0-1 1v7a1 1 0 0 0 1 1h7a1 1 0 0 0 1-1v-7a1 1 0 0 0-1-1H7zm0-2a3 3 0 0 1 3-3h7a3 3 0 0 1 3 3v7a3 3 0 0 1-3 3v-2a1 1 0 0 0 1-1V7a1 1 0 0 0-1-1h-7a1 1 0 0 0-1 1H7z"/></svg>'
)
_LUCIDE_CLOSE = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24">'
    '<path fill="{fg}" '
    'd="M5.293 6.707a1 1 0 0 1 1.414-1.414L12 10.586l5.293-5.293a1 1 0 0 1 1.414 1.414L13.414 12l5.293 5.293a1 1 0 0 1-1.414 1.414L12 13.414l-5.293 5.293a1 1 0 0 1-1.414-1.414L10.586 12 5.293 6.707z"/></svg>'
)

_MAIL_ICON_SVG = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 256 256" fill="none">'
    '<defs><linearGradient id="bg" x1="128" y1="24" x2="128" y2="232" gradientUnits="userSpaceOnUse">'
    '<stop offset="0" stop-color="#3CC8FF"/><stop offset="0.52" stop-color="#1E88FF"/>'
    '<stop offset="1" stop-color="#005CFE"/></linearGradient>'
    '<clipPath id="c"><rect x="50" y="74" width="156" height="110" rx="18"/></clipPath></defs>'
    '<rect x="24" y="24" width="208" height="208" rx="52" fill="url(#bg)"/>'
    '<g clip-path="url(#c)"><rect x="50" y="74" width="156" height="110" rx="18" fill="#FFFFFF"/>'
    '<path d="M50 184L108 130H148L206 184H50Z" fill="#DCEBFF"/>'
    '<path d="M48 74L121 136C125 139.4 131 139.4 135 136L208 74H48Z" fill="#FFFFFF"/>'
    '<path d="M52 76L121 134.8C125 138.2 131 138.2 135 134.8L204 76" stroke="#C6DFFC" stroke-width="5" stroke-linecap="round"/></g>'
    "</svg>"
)

_PROVIDERS: list[dict[str, str]] = [
    {
        "id": "google",
        "title": "Google",
        "subtitle": "Gmail",
        "mode": "oauth_google",
        "imap": "imap.gmail.com:993",
        "smtp": "smtp.gmail.com:587",
    },
    {
        "id": "outlook",
        "title": "Outlook",
        "subtitle": "Microsoft 365",
        "mode": "oauth_microsoft",
        "imap": "outlook.office365.com:993",
        "smtp": "smtp.office365.com:587",
    },
    {
        "id": "icloud",
        "title": "iCloud",
        "subtitle": "iCloud Mail",
        "mode": "imap",
        "imap": "imap.mail.me.com:993",
        "smtp": "smtp.mail.me.com:587",
    },
    {
        "id": "qq",
        "title": "QQ Mail",
        "subtitle": "qq.com",
        "mode": "imap",
        "imap": "imap.qq.com:993",
        "smtp": "smtp.qq.com:465",
    },
    {
        "id": "163",
        "title": "163 Mail",
        "subtitle": "163.com",
        "mode": "imap",
        "imap": "imap.163.com:993",
        "smtp": "smtp.163.com:465",
    },
    {
        "id": "imap",
        "title": "IMAP",
        "subtitle": "Custom server",
        "mode": "imap",
        "imap": "",
        "smtp": "",
    },
]

_CSS_LIGHT = """
window, .mail-root {
  background-color: #ffffff;
  color: #1d1d1f;
}
.mail-sidebar {
  background-color: #f3f3f5;
}
.mail-list-pane {
  background-color: #ffffff;
}
.mail-reader-pane {
  background-color: #ffffff;
}
.mail-toolbar {
  min-height: 46px;
  padding: 0 10px;
}
.mail-divider-v {
  background-color: rgba(0, 0, 0, 0.08);
  min-width: 1px;
}
.mail-divider-h {
  background-color: rgba(0, 0, 0, 0.08);
  min-height: 1px;
}
.mail-brand-title {
  font-size: 15px;
  font-weight: 600;
  color: #1d1d1f;
}
.mail-folder-title {
  font-size: 14px;
  font-weight: 600;
  color: #1d1d1f;
}
.mail-muted {
  color: #6e6e73;
}
.mail-win-btn {
  min-width: 30px;
  min-height: 30px;
  padding: 6px;
  border-radius: 7px;
  background: transparent;
  border: none;
  box-shadow: none;
}
.mail-win-btn:hover {
  background-color: rgba(0, 0, 0, 0.07);
}
.mail-win-close:hover {
  background-color: rgba(229, 72, 77, 0.16);
}
.mail-tool-btn {
  min-height: 30px;
  padding: 4px 9px;
  border-radius: 7px;
  background: transparent;
  border: none;
  box-shadow: none;
  color: #1d1d1f;
}
.mail-tool-btn:hover {
  background-color: rgba(0, 0, 0, 0.06);
}
.mail-tool-btn:checked {
  background-color: rgba(10, 132, 255, 0.14);
  color: #0066dc;
}
.mail-primary-btn {
  min-height: 30px;
  padding: 4px 12px;
  border-radius: 7px;
  background-color: #0a84ff;
  color: #ffffff;
  font-weight: 600;
  border: none;
  box-shadow: none;
}
.mail-primary-btn:hover {
  background-color: #0070e0;
}
.mail-folder-list {
  background: transparent;
}
.mail-folder-list row {
  border-radius: 8px;
  margin: 1px 8px;
  padding: 6px 10px;
}
.mail-folder-list row:hover {
  background-color: rgba(0, 0, 0, 0.05);
}
.mail-folder-list row:selected {
  background-color: rgba(10, 132, 255, 0.14);
  color: #0066dc;
}
.mail-unread-pill {
  font-size: 11px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 999px;
  background-color: rgba(10, 132, 255, 0.15);
  color: #0066dc;
}
.mail-msg-list {
  background: transparent;
}
.mail-msg-list row {
  padding: 10px 12px;
  border-bottom: 1px solid rgba(0, 0, 0, 0.06);
}
.mail-msg-list row:hover {
  background-color: rgba(0, 0, 0, 0.035);
}
.mail-msg-list row:selected {
  background-color: #e8f2ff;
  color: #1d1d1f;
}
.mail-dot {
  min-width: 8px;
  min-height: 8px;
  border-radius: 999px;
  background-color: #0a84ff;
}
.mail-avatar {
  min-width: 36px;
  min-height: 36px;
  border-radius: 999px;
  background-color: rgba(10, 132, 255, 0.14);
  color: #0066dc;
  font-weight: 700;
  font-size: 14px;
}
.mail-subject {
  font-size: 18px;
  font-weight: 700;
  color: #1d1d1f;
}
.mail-body-view {
  background-color: #ffffff;
  color: #1d1d1f;
  font-size: 14px;
}
.mail-ai-card {
  background-color: #f3f7ff;
  border: 1px solid rgba(10, 132, 255, 0.22);
  border-radius: 10px;
  padding: 12px 14px;
}
.mail-provider-card {
  border-radius: 10px;
  padding: 12px;
  border: 1px solid rgba(0, 0, 0, 0.10);
  background-color: #f7f8fa;
}
.mail-provider-card:hover {
  border-color: #0a84ff;
  background-color: #eef5ff;
}
.mail-provider-selected {
  border-color: #0a84ff;
  background-color: rgba(10, 132, 255, 0.10);
}
.mail-status-error {
  color: #d93025;
}
"""

_CSS_DARK = """
window, .mail-root {
  background-color: #1c1c1e;
  color: #f5f5f7;
}
.mail-sidebar {
  background-color: #252527;
}
.mail-list-pane {
  background-color: #1c1c1e;
}
.mail-reader-pane {
  background-color: #1c1c1e;
}
.mail-toolbar {
  min-height: 46px;
  padding: 0 10px;
}
.mail-divider-v {
  background-color: rgba(255, 255, 255, 0.09);
  min-width: 1px;
}
.mail-divider-h {
  background-color: rgba(255, 255, 255, 0.09);
  min-height: 1px;
}
.mail-brand-title {
  font-size: 15px;
  font-weight: 600;
  color: #f5f5f7;
}
.mail-folder-title {
  font-size: 14px;
  font-weight: 600;
  color: #f5f5f7;
}
.mail-muted {
  color: #a1a1a6;
}
.mail-win-btn {
  min-width: 30px;
  min-height: 30px;
  padding: 6px;
  border-radius: 7px;
  background: transparent;
  border: none;
  box-shadow: none;
}
.mail-win-btn:hover {
  background-color: rgba(255, 255, 255, 0.10);
}
.mail-win-close:hover {
  background-color: rgba(229, 72, 77, 0.28);
}
.mail-tool-btn {
  min-height: 30px;
  padding: 4px 9px;
  border-radius: 7px;
  background: transparent;
  border: none;
  box-shadow: none;
  color: #f5f5f7;
}
.mail-tool-btn:hover {
  background-color: rgba(255, 255, 255, 0.09);
}
.mail-tool-btn:checked {
  background-color: rgba(10, 132, 255, 0.24);
  color: #5ac8fa;
}
.mail-primary-btn {
  min-height: 30px;
  padding: 4px 12px;
  border-radius: 7px;
  background-color: #0a84ff;
  color: #ffffff;
  font-weight: 600;
  border: none;
  box-shadow: none;
}
.mail-primary-btn:hover {
  background-color: #2b95ff;
}
.mail-folder-list {
  background: transparent;
}
.mail-folder-list row {
  border-radius: 8px;
  margin: 1px 8px;
  padding: 6px 10px;
}
.mail-folder-list row:hover {
  background-color: rgba(255, 255, 255, 0.07);
}
.mail-folder-list row:selected {
  background-color: rgba(10, 132, 255, 0.24);
  color: #6cb6ff;
}
.mail-unread-pill {
  font-size: 11px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 999px;
  background-color: rgba(10, 132, 255, 0.28);
  color: #7cc0ff;
}
.mail-msg-list {
  background: transparent;
}
.mail-msg-list row {
  padding: 10px 12px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.07);
}
.mail-msg-list row:hover {
  background-color: rgba(255, 255, 255, 0.05);
}
.mail-msg-list row:selected {
  background-color: #1f334d;
  color: #f5f5f7;
}
.mail-dot {
  min-width: 8px;
  min-height: 8px;
  border-radius: 999px;
  background-color: #0a84ff;
}
.mail-avatar {
  min-width: 36px;
  min-height: 36px;
  border-radius: 999px;
  background-color: rgba(10, 132, 255, 0.25);
  color: #7cc0ff;
  font-weight: 700;
  font-size: 14px;
}
.mail-subject {
  font-size: 18px;
  font-weight: 700;
  color: #f5f5f7;
}
.mail-body-view {
  background-color: #1c1c1e;
  color: #f5f5f7;
  font-size: 14px;
}
.mail-ai-card {
  background-color: #202b3d;
  border: 1px solid rgba(10, 132, 255, 0.30);
  border-radius: 10px;
  padding: 12px 14px;
}
.mail-provider-card {
  border-radius: 10px;
  padding: 12px;
  border: 1px solid rgba(255, 255, 255, 0.12);
  background-color: #2c2c2e;
}
.mail-provider-card:hover {
  border-color: #0a84ff;
  background-color: #253447;
}
.mail-provider-selected {
  border-color: #0a84ff;
  background-color: rgba(10, 132, 255, 0.20);
}
.mail-status-error {
  color: #ff6b6b;
}
"""


def _is_dark_mode() -> bool:
    home = os.environ.get("YUOS_OWNER_HOME") or os.environ.get("HOME") or ""
    if home:
        mode_file = Path(home) / ".config/cosmic/com.yuos.Theme.Mode/v1/is_dark"
        try:
            return mode_file.read_text(encoding="utf-8").strip().lower() == "true"
        except OSError:
            pass
    return False


def _svg_texture(svg: str, size: int = 16) -> Gdk.Texture:
    loader = GdkPixbuf.PixbufLoader.new_with_type("svg")
    loader.set_size(size, size)
    loader.write(svg.encode("utf-8"))
    loader.close()
    return Gdk.Texture.new_for_pixbuf(loader.get_pixbuf())


def _svg_image(svg: str, size: int = 16) -> Gtk.Image:
    img = Gtk.Image.new_from_paintable(_svg_texture(svg, size))
    img.set_pixel_size(size)
    return img


def _parse_sender(raw: str) -> tuple[str, str]:
    text = (raw or "").strip()
    if not text:
        return "Unknown", ""
    m = re.match(r"^(.*?)<([^>]+)>$", text)
    if m:
        name = m.group(1).strip().strip('"')
        addr = m.group(2).strip()
        return name or addr, addr
    return text, text if "@" in text else ""


def _short_date(iso: str) -> str:
    if not iso:
        return ""
    try:
        dt = datetime.fromisoformat(iso.replace("Z", "+00:00")).astimezone()
        now = datetime.now().astimezone()
        if dt.date() == now.date():
            return dt.strftime("%H:%M")
        return dt.strftime("%b %d")
    except ValueError:
        return iso[:10]


def _folder_icon_name(folder: dict[str, Any]) -> str:
    uses = folder.get("special_use") or []
    if "inbox" in uses:
        return "mail-inbox-symbolic"
    if "drafts" in uses:
        return "document-edit-symbolic"
    if "sent" in uses:
        return "mail-send-symbolic"
    if "archives" in uses:
        return "folder-symbolic"
    if "trash" in uses:
        return "user-trash-symbolic"
    return "folder-symbolic"


def _run_bg(work: Callable[[], Any], on_done: Callable[[Any, Exception | None], None]) -> None:
    def _worker() -> None:
        try:
            res = work()
            GLib.idle_add(lambda: (on_done(res, None), False)[1])
        except Exception as exc:  # noqa: BLE001
            err = exc
            GLib.idle_add(lambda: (on_done(None, err), False)[1])

    threading.Thread(target=_worker, daemon=True).start()


def _make_window_controls(win: Gtk.Window, is_dark: bool, *, show_minmax: bool = True) -> Gtk.Box:
    fg = "#f5f5f7" if is_dark else "#232323"
    box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=2)
    box.set_valign(Gtk.Align.CENTER)

    if show_minmax:
        min_btn = Gtk.Button()
        min_btn.set_child(_svg_image(_LUCIDE_MINIMIZE.format(fg=fg), 16))
        min_btn.add_css_class("mail-win-btn")
        min_btn.set_tooltip_text("Minimize")
        min_btn.connect("clicked", lambda _b: win.minimize())
        box.append(min_btn)

        max_btn = Gtk.Button()
        max_img = _svg_image(_LUCIDE_MAXIMIZE.format(fg=fg), 16)
        max_btn.set_child(max_img)
        max_btn.add_css_class("mail-win-btn")
        max_btn.set_tooltip_text("Maximize")

        def _toggle_max(_b: Gtk.Button) -> None:
            if win.is_maximized():
                win.unmaximize()
            else:
                win.maximize()

        def _sync_max(_w: Gtk.Window, _p: Any) -> None:
            svg = _LUCIDE_RESTORE if win.is_maximized() else _LUCIDE_MAXIMIZE
            max_btn.set_child(_svg_image(svg.format(fg=fg), 16))

        max_btn.connect("clicked", _toggle_max)
        win.connect("notify::maximized", _sync_max)
        box.append(max_btn)

    close_btn = Gtk.Button()
    close_btn.set_child(_svg_image(_LUCIDE_CLOSE.format(fg=fg), 16))
    close_btn.add_css_class("mail-win-btn")
    close_btn.add_css_class("mail-win-close")
    close_btn.set_tooltip_text("Close")
    close_btn.connect("clicked", lambda _b: win.close())
    box.append(close_btn)
    return box


class ComposeWindow(Adw.Window):
    def __init__(
        self,
        parent: "MailWindow",
        *,
        is_dark: bool,
        to: str = "",
        cc: str = "",
        subject: str = "",
        body: str = "",
        draft_id: str | None = None,
    ) -> None:
        super().__init__(transient_for=parent, modal=True, default_width=620, default_height=520)
        self.parent_win = parent
        self.draft_id = draft_id
        self.set_title("New Message")

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        root.add_css_class("mail-root")
        self.set_content(root)

        handle = Gtk.WindowHandle()
        bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        bar.add_css_class("mail-toolbar")

        send_btn = Gtk.Button(label="Send")
        send_btn.add_css_class("mail-primary-btn")
        send_btn.connect("clicked", self._on_send)
        self.send_btn = send_btn

        draft_btn = Gtk.Button(label="Save Draft")
        draft_btn.add_css_class("mail-tool-btn")
        draft_btn.connect("clicked", self._on_save_draft)
        self.draft_btn = draft_btn

        ai_toggle = Gtk.ToggleButton(label="Yu AI")
        ai_toggle.add_css_class("mail-tool-btn")
        ai_toggle.connect("toggled", lambda b: self.ai_bar.set_visible(b.get_active()))

        spacer = Gtk.Box()
        spacer.set_hexpand(True)

        bar.append(send_btn)
        bar.append(draft_btn)
        bar.append(ai_toggle)
        bar.append(spacer)
        bar.append(_make_window_controls(self, is_dark, show_minmax=False))
        handle.set_child(bar)
        root.append(handle)

        div = Gtk.Box()
        div.add_css_class("mail-divider-h")
        root.append(div)

        form = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        form.set_margin_top(12)
        form.set_margin_bottom(12)
        form.set_margin_start(16)
        form.set_margin_end(16)
        form.set_vexpand(True)

        def _row(label: str, value: str, placeholder: str) -> Gtk.Entry:
            r = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            lbl = Gtk.Label(label=label, xalign=0.0)
            lbl.set_size_request(58, -1)
            lbl.add_css_class("mail-muted")
            entry = Gtk.Entry(text=value, placeholder_text=placeholder)
            entry.set_hexpand(True)
            r.append(lbl)
            r.append(entry)
            form.append(r)
            return entry

        self.to_entry = _row("To", to, "name@example.com")
        self.cc_entry = _row("Cc", cc, "")
        self.subject_entry = _row("Subject", subject, "")

        # Optional Yu AI compose bar
        self.ai_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.ai_bar.set_visible(False)
        self.ai_intent = Gtk.Entry(placeholder_text="Describe what to write...")
        self.ai_intent.set_hexpand(True)
        self.ai_style = Gtk.DropDown.new_from_strings(["Formal", "Casual", "Short"])
        ai_go = Gtk.Button(label="Generate")
        ai_go.add_css_class("mail-primary-btn")
        ai_go.connect("clicked", self._on_ai_generate)
        self.ai_go = ai_go
        self.ai_bar.append(self.ai_intent)
        self.ai_bar.append(self.ai_style)
        self.ai_bar.append(ai_go)
        form.append(self.ai_bar)

        scroller = Gtk.ScrolledWindow()
        scroller.set_vexpand(True)
        scroller.set_hexpand(True)
        self.body_view = Gtk.TextView()
        self.body_view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.body_view.set_top_margin(8)
        self.body_view.set_bottom_margin(8)
        self.body_view.set_left_margin(6)
        self.body_view.set_right_margin(6)
        self.body_view.add_css_class("mail-body-view")
        self.body_view.get_buffer().set_text(body)
        scroller.set_child(self.body_view)
        form.append(scroller)

        self.status_lbl = Gtk.Label(label="", xalign=0.0)
        self.status_lbl.add_css_class("mail-status-error")
        self.status_lbl.set_wrap(True)
        self.status_lbl.set_visible(False)
        form.append(self.status_lbl)

        root.append(form)

    def _body_text(self) -> str:
        buf = self.body_view.get_buffer()
        return buf.get_text(buf.get_start_iter(), buf.get_end_iter(), True)

    def _set_busy(self, busy: bool, err: str = "") -> None:
        self.send_btn.set_sensitive(not busy)
        self.draft_btn.set_sensitive(not busy)
        self.ai_go.set_sensitive(not busy)
        self.status_lbl.set_text(err)
        self.status_lbl.set_visible(bool(err))

    def _on_ai_generate(self, _b: Gtk.Button) -> None:
        intent = self.ai_intent.get_text().strip()
        if not intent:
            return
        styles = ("formal", "casual", "short")
        style = styles[min(self.ai_style.get_selected(), 2)]
        self._set_busy(True)

        def _work() -> dict[str, Any]:
            return ai_helpers.smart_compose(
                intent=intent,
                style=style,
                subject=self.subject_entry.get_text().strip(),
                existing_draft=self._body_text(),
            )

        def _done(res: Any, err: Exception | None) -> None:
            if err or not isinstance(res, dict) or "error" in res:
                msg = str(err) if err else str((res or {}).get("error", "AI generation failed"))
                self._set_busy(False, msg)
                return
            if res.get("subject") and not self.subject_entry.get_text().strip():
                self.subject_entry.set_text(str(res["subject"]))
            if res.get("body"):
                self.body_view.get_buffer().set_text(str(res["body"]))
            self._set_busy(False)

        _run_bg(_work, _done)

    def _on_save_draft(self, _b: Gtk.Button) -> None:
        account_id = self.parent_win.active_account_id
        if not account_id:
            return
        to = self.to_entry.get_text().strip()
        cc = self.cc_entry.get_text().strip()
        subject = self.subject_entry.get_text().strip()
        body = self._body_text()
        if not to or not subject:
            self._set_busy(False, "To and Subject are required.")
            return
        argv = ["--account", account_id, "--to", to, "--subject", subject, "--body", body]
        if cc:
            argv.extend(["--cc", cc])
        if self.draft_id:
            argv.extend(["--id", self.draft_id, "--source-account", account_id])
        self._set_busy(True)

        def _done(res: Any, err: Exception | None) -> None:
            if err or not isinstance(res, dict) or "error" in res:
                msg = str(err) if err else str((res or {}).get("error", "Save failed"))
                self._set_busy(False, msg)
                return
            self.parent_win.refresh_all()
            self.close()

        _run_bg(lambda: self.parent_win.run_fn("draft_save", argv), _done)

    def _on_send(self, _b: Gtk.Button) -> None:
        account_id = self.parent_win.active_account_id
        if not account_id:
            return
        to = self.to_entry.get_text().strip()
        cc = self.cc_entry.get_text().strip()
        subject = self.subject_entry.get_text().strip()
        body = self._body_text()
        if not to or not subject or not body.strip():
            self._set_busy(False, "To, Subject, and Body are required.")
            return
        argv = ["--account", account_id, "--to", to, "--subject", subject, "--body", body, "--confirm"]
        if cc:
            argv.extend(["--cc", cc])
        self._set_busy(True)

        def _done(res: Any, err: Exception | None) -> None:
            if err or not isinstance(res, dict) or "error" in res:
                msg = str(err) if err else str((res or {}).get("error", "Send failed"))
                self._set_busy(False, msg)
                return
            self.parent_win.refresh_all()
            self.close()

        _run_bg(lambda: self.parent_win.run_fn("send", argv), _done)


class AddAccountWindow(Adw.Window):
    def __init__(self, parent: "MailWindow", *, is_dark: bool) -> None:
        super().__init__(transient_for=parent, modal=True, default_width=460, default_height=460)
        self.parent_win = parent
        self.selected_provider: dict[str, str] = _PROVIDERS[0]
        self.provider_buttons: dict[str, Gtk.Button] = {}
        self.use_google_imap = False
        self.set_title("Add Account")

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        root.add_css_class("mail-root")
        self.set_content(root)

        handle = Gtk.WindowHandle()
        bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        bar.add_css_class("mail-toolbar")
        title = Gtk.Label(label="Add Account")
        title.add_css_class("mail-brand-title")
        spacer = Gtk.Box()
        spacer.set_hexpand(True)
        bar.append(title)
        bar.append(spacer)
        bar.append(_make_window_controls(self, is_dark, show_minmax=False))
        handle.set_child(bar)
        root.append(handle)

        div = Gtk.Box()
        div.add_css_class("mail-divider-h")
        root.append(div)

        scroller = Gtk.ScrolledWindow()
        scroller.set_vexpand(True)
        body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        body.set_margin_top(16)
        body.set_margin_bottom(16)
        body.set_margin_start(18)
        body.set_margin_end(18)
        scroller.set_child(body)
        root.append(scroller)

        # Provider grid (2 rows x 3 cols)
        grid = Gtk.Grid(column_spacing=8, row_spacing=8, column_homogeneous=True)
        for idx, prov in enumerate(_PROVIDERS):
            btn = Gtk.Button()
            btn.add_css_class("mail-provider-card")
            inner = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            t = Gtk.Label(label=prov["title"], xalign=0.0)
            t.add_css_class("mail-folder-title")
            sub = Gtk.Label(label=prov["subtitle"], xalign=0.0)
            sub.add_css_class("mail-muted")
            inner.append(t)
            inner.append(sub)
            btn.set_child(inner)
            btn.connect("clicked", lambda _b, p=prov: self._select_provider(p))
            grid.attach(btn, idx % 3, idx // 3, 1, 1)
            self.provider_buttons[prov["id"]] = btn
        body.append(grid)

        # Dynamic form container
        self.form_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        body.append(self.form_box)

        self.status_lbl = Gtk.Label(label="", xalign=0.0)
        self.status_lbl.set_wrap(True)
        self.status_lbl.set_visible(False)
        body.append(self.status_lbl)

        self._select_provider(_PROVIDERS[0])

    def _clear_form(self) -> None:
        while child := self.form_box.get_first_child():
            self.form_box.remove(child)

    def _set_status(self, text: str, *, error: bool = False) -> None:
        self.status_lbl.set_text(text)
        self.status_lbl.set_visible(bool(text))
        if error:
            self.status_lbl.add_css_class("mail-status-error")
        else:
            self.status_lbl.remove_css_class("mail-status-error")

    def _select_provider(self, prov: dict[str, str]) -> None:
        self.selected_provider = prov
        self.use_google_imap = False
        for pid, btn in self.provider_buttons.items():
            if pid == prov["id"]:
                btn.add_css_class("mail-provider-selected")
            else:
                btn.remove_css_class("mail-provider-selected")
        self._set_status("")
        self._rebuild_form()

    def _rebuild_form(self) -> None:
        self._clear_form()
        prov = self.selected_provider
        mode = prov["mode"]

        if mode in ("oauth_google", "oauth_microsoft") and not self.use_google_imap:
            oauth_key = "google" if mode == "oauth_google" else "microsoft"
            status = transport.oauth_status(oauth_key)

            client_id_entry: Gtk.Entry | None = None
            client_secret_entry: Gtk.Entry | None = None
            tenant_entry: Gtk.Entry | None = None

            if not status["client_configured"]:
                client_id_entry = Gtk.Entry(
                    placeholder_text="Google OAuth Client ID"
                    if oauth_key == "google"
                    else "Microsoft OAuth Client ID"
                )
                self.form_box.append(client_id_entry)
                if oauth_key == "google":
                    client_secret_entry = Gtk.Entry(placeholder_text="Google OAuth Client Secret")
                    client_secret_entry.set_visibility(False)
                    self.form_box.append(client_secret_entry)
                else:
                    tenant_entry = Gtk.Entry(text="common", placeholder_text="Tenant ID (common)")
                    self.form_box.append(tenant_entry)

            sign_in_btn = Gtk.Button(
                label=f"Connect {prov['title']}" if status["signed_in"] else f"Sign in with {prov['title']}"
            )
            sign_in_btn.add_css_class("mail-primary-btn")

            def _do_oauth(_b: Gtk.Button) -> None:
                sign_in_btn.set_sensitive(False)
                self._set_status("Waiting for browser authorization...")
                cid = client_id_entry.get_text().strip() if client_id_entry else ""
                csec = client_secret_entry.get_text().strip() if client_secret_entry else ""
                tid = tenant_entry.get_text().strip() if tenant_entry else ""

                def _work() -> dict[str, Any]:
                    if cid:
                        transport.store_oauth_client_config(
                            oauth_key, client_id=cid, client_secret=csec, tenant_id=tid
                        )
                    st = transport.oauth_status(oauth_key)
                    if not st["signed_in"]:
                        transport.run_oauth_login(
                            oauth_key,
                            on_output=lambda line: GLib.idle_add(
                                lambda ln=line: (self._set_status(ln), False)[1]
                            ),
                        )
                    backend = "gmail" if oauth_key == "google" else "outlook"
                    addr, name = transport.fetch_oauth_profile(backend)
                    res = self.parent_win.run_fn(
                        "accounts",
                        ["--email", addr, "--name", name, "--backend", backend],
                    )
                    if isinstance(res, dict) and "error" in res:
                        raise RuntimeError(str(res["error"]))
                    acct_id = (res.get("created") or {}).get("id")
                    if acct_id:
                        self.parent_win.run_fn("sync", ["--account", acct_id])
                    return {"account_id": acct_id}

                def _done(res: Any, err: Exception | None) -> None:
                    sign_in_btn.set_sensitive(True)
                    if err:
                        self._set_status(str(err), error=True)
                        return
                    acct_id = (res or {}).get("account_id")
                    self.parent_win.refresh_all(select_account=acct_id)
                    self.close()

                _run_bg(_work, _done)

            sign_in_btn.connect("clicked", _do_oauth)
            self.form_box.append(sign_in_btn)

            if oauth_key == "google":
                alt = Gtk.Button(label="Use App Password (IMAP)")
                alt.add_css_class("mail-tool-btn")

                def _switch_imap(_b: Gtk.Button) -> None:
                    self.use_google_imap = True
                    self._rebuild_form()

                alt.connect("clicked", _switch_imap)
                self.form_box.append(alt)
            return

        # Standard IMAP / App Password form (auto-filled for Gmail/iCloud/QQ/163)
        email_entry = Gtk.Entry(placeholder_text="Email address")
        name_entry = Gtk.Entry(placeholder_text="Display name (optional)")
        pass_entry = Gtk.Entry(placeholder_text="App password")
        pass_entry.set_visibility(False)
        imap_entry = Gtk.Entry(text=prov["imap"], placeholder_text="IMAP host:993")
        smtp_entry = Gtk.Entry(text=prov["smtp"], placeholder_text="SMTP host:587")

        self.form_box.append(email_entry)
        self.form_box.append(pass_entry)
        self.form_box.append(name_entry)

        if prov["id"] == "imap":
            self.form_box.append(imap_entry)
            self.form_box.append(smtp_entry)
        else:
            exp = Gtk.Expander(label=f"{prov['imap']} · {prov['smtp']}")
            srv_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
            srv_box.set_margin_top(6)
            srv_box.append(imap_entry)
            srv_box.append(smtp_entry)
            exp.set_child(srv_box)
            self.form_box.append(exp)

        connect_btn = Gtk.Button(label="Connect")
        connect_btn.add_css_class("mail-primary-btn")

        def _do_imap(_b: Gtk.Button) -> None:
            addr = email_entry.get_text().strip()
            pwd = pass_entry.get_text()
            imap_ep = imap_entry.get_text().strip()
            smtp_ep = smtp_entry.get_text().strip()
            name = name_entry.get_text().strip()
            if not addr or not pwd or not imap_ep or not smtp_ep:
                self._set_status("Fill in email, app password, and server addresses.", error=True)
                return
            connect_btn.set_sensitive(False)
            self._set_status("Connecting...")

            def _work() -> dict[str, Any]:
                argv = [
                    "--email",
                    addr,
                    "--backend",
                    "imap",
                    "--imap-endpoint",
                    imap_ep,
                    "--smtp-endpoint",
                    smtp_ep,
                    "--username",
                    addr,
                    "--password",
                    pwd,
                ]
                if name:
                    argv.extend(["--name", name])
                res = self.parent_win.run_fn("accounts", argv)
                if isinstance(res, dict) and "error" in res:
                    raise RuntimeError(str(res["error"]))
                acct_id = (res.get("created") or {}).get("id")
                if acct_id:
                    sync_res = self.parent_win.run_fn("sync", ["--account", acct_id])
                    if isinstance(sync_res, dict) and "error" in sync_res:
                        return {"account_id": acct_id, "warning": str(sync_res["error"])}
                return {"account_id": acct_id}

            def _done(res: Any, err: Exception | None) -> None:
                connect_btn.set_sensitive(True)
                if err:
                    self._set_status(str(err), error=True)
                    return
                acct_id = (res or {}).get("account_id")
                self.parent_win.refresh_all(select_account=acct_id)
                warn = (res or {}).get("warning")
                if warn:
                    self._set_status(f"Saved, sync failed: {warn}", error=True)
                else:
                    self.close()

            _run_bg(_work, _done)

        connect_btn.connect("clicked", _do_imap)
        self.form_box.append(connect_btn)


class MailWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application, run_fn: Callable[[str, list[str]], dict]) -> None:
        super().__init__(application=app, default_width=1080, default_height=700, title="Email")
        self.run_fn = run_fn
        self.is_dark = _is_dark_mode()

        self.accounts: list[dict[str, Any]] = []
        self.active_account_id: str | None = None
        self.folders: list[dict[str, Any]] = []
        self.active_folder_id: str = "INBOX"
        self.messages: list[dict[str, Any]] = []
        self.selected_message: dict[str, Any] | None = None
        self.unread_only: bool = False
        self.search_query: str = ""
        self._suppress_account_signal = False
        self._suppress_folder_signal = False
        self._suppress_msg_signal = False

        self._apply_theme()
        self._build_ui()
        self.refresh_all()

    def _apply_theme(self) -> None:
        style = Adw.StyleManager.get_default()
        style.set_color_scheme(
            Adw.ColorScheme.FORCE_DARK if self.is_dark else Adw.ColorScheme.FORCE_LIGHT
        )
        provider = Gtk.CssProvider()
        provider.load_from_data((_CSS_DARK if self.is_dark else _CSS_LIGHT).encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

    def _build_ui(self) -> None:
        root = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        root.add_css_class("mail-root")
        self.set_content(root)

        # ---- Left Sidebar (216px) ----
        sidebar = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        sidebar.set_size_request(216, -1)
        sidebar.add_css_class("mail-sidebar")

        side_handle = Gtk.WindowHandle()
        side_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        side_bar.add_css_class("mail-toolbar")
        side_bar.append(_svg_image(_MAIL_ICON_SVG, 22))
        brand = Gtk.Label(label="Email", xalign=0.0)
        brand.add_css_class("mail-brand-title")
        side_bar.append(brand)
        side_handle.set_child(side_bar)
        sidebar.append(side_handle)

        acct_wrap = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        acct_wrap.set_margin_start(10)
        acct_wrap.set_margin_end(10)
        acct_wrap.set_margin_top(4)
        acct_wrap.set_margin_bottom(8)
        self.account_dropdown = Gtk.DropDown.new_from_strings(["Local Mailbox"])
        self.account_dropdown.connect("notify::selected", self._on_account_changed)
        acct_wrap.append(self.account_dropdown)
        sidebar.append(acct_wrap)

        folder_scroll = Gtk.ScrolledWindow()
        folder_scroll.set_vexpand(True)
        folder_scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        self.folder_list = Gtk.ListBox()
        self.folder_list.add_css_class("mail-folder-list")
        self.folder_list.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.folder_list.connect("row-selected", self._on_folder_selected)
        folder_scroll.set_child(self.folder_list)
        sidebar.append(folder_scroll)

        add_wrap = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        add_wrap.set_margin_start(10)
        add_wrap.set_margin_end(10)
        add_wrap.set_margin_top(6)
        add_wrap.set_margin_bottom(10)
        add_btn = Gtk.Button()
        add_btn.add_css_class("mail-tool-btn")
        add_btn.set_hexpand(True)
        add_inner = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        add_inner.append(Gtk.Image.new_from_icon_name("list-add-symbolic"))
        add_inner.append(Gtk.Label(label="Add Account"))
        add_btn.set_child(add_inner)
        add_btn.connect("clicked", lambda _b: AddAccountWindow(self, is_dark=self.is_dark).present())
        add_wrap.append(add_btn)
        sidebar.append(add_wrap)

        root.append(sidebar)
        div1 = Gtk.Box()
        div1.add_css_class("mail-divider-v")
        root.append(div1)

        # ---- Middle Message List (296px) ----
        list_pane = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        list_pane.set_size_request(296, -1)
        list_pane.add_css_class("mail-list-pane")

        list_handle = Gtk.WindowHandle()
        list_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        list_bar.add_css_class("mail-toolbar")
        self.folder_title = Gtk.Label(label="Inbox", xalign=0.0)
        self.folder_title.add_css_class("mail-folder-title")
        self.folder_title.set_hexpand(True)

        unread_btn = Gtk.ToggleButton()
        unread_btn.set_child(Gtk.Image.new_from_icon_name("mail-unread-symbolic"))
        unread_btn.add_css_class("mail-tool-btn")
        unread_btn.set_tooltip_text("Unread only")
        unread_btn.connect("toggled", self._on_unread_toggled)

        sync_btn = Gtk.Button()
        sync_btn.set_child(Gtk.Image.new_from_icon_name("view-refresh-symbolic"))
        sync_btn.add_css_class("mail-tool-btn")
        sync_btn.set_tooltip_text("Sync")
        sync_btn.connect("clicked", self._on_sync)
        self.sync_btn = sync_btn

        list_bar.append(self.folder_title)
        list_bar.append(unread_btn)
        list_bar.append(sync_btn)
        list_handle.set_child(list_bar)
        list_pane.append(list_handle)

        search_wrap = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        search_wrap.set_margin_start(10)
        search_wrap.set_margin_end(10)
        search_wrap.set_margin_bottom(8)
        self.search_entry = Gtk.SearchEntry(placeholder_text="Search")
        self.search_entry.set_hexpand(True)
        self.search_entry.connect("activate", self._on_search_changed)
        self.search_entry.connect("search-changed", self._on_search_changed)
        search_wrap.append(self.search_entry)
        list_pane.append(search_wrap)

        div_lh = Gtk.Box()
        div_lh.add_css_class("mail-divider-h")
        list_pane.append(div_lh)

        msg_scroll = Gtk.ScrolledWindow()
        msg_scroll.set_vexpand(True)
        msg_scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        self.msg_list = Gtk.ListBox()
        self.msg_list.add_css_class("mail-msg-list")
        self.msg_list.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.msg_list.connect("row-selected", self._on_message_selected)
        msg_scroll.set_child(self.msg_list)
        list_pane.append(msg_scroll)

        root.append(list_pane)
        div2 = Gtk.Box()
        div2.add_css_class("mail-divider-v")
        root.append(div2)

        # ---- Right Reader Pane (fill) ----
        reader_pane = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        reader_pane.set_hexpand(True)
        reader_pane.add_css_class("mail-reader-pane")

        reader_handle = Gtk.WindowHandle()
        reader_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        reader_bar.add_css_class("mail-toolbar")

        compose_btn = Gtk.Button()
        compose_btn.add_css_class("mail-primary-btn")
        compose_inner = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        compose_inner.append(Gtk.Image.new_from_icon_name("document-edit-symbolic"))
        compose_inner.append(Gtk.Label(label="Compose"))
        compose_btn.set_child(compose_inner)
        compose_btn.connect(
            "clicked", lambda _b: ComposeWindow(self, is_dark=self.is_dark).present()
        )
        reader_bar.append(compose_btn)

        self.msg_actions = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=2)
        self.msg_actions.set_visible(False)

        def _act(icon_name: str, tip: str, cb: Callable[[Gtk.Button], None]) -> Gtk.Button:
            b = Gtk.Button()
            b.set_child(Gtk.Image.new_from_icon_name(icon_name))
            b.add_css_class("mail-tool-btn")
            b.set_tooltip_text(tip)
            b.connect("clicked", cb)
            return b

        self.msg_actions.append(_act("mail-reply-sender-symbolic", "Reply", self._on_reply))
        self.msg_actions.append(_act("mail-forward-symbolic", "Forward", self._on_forward))
        self.msg_actions.append(_act("folder-symbolic", "Archive", lambda _b: self._move_selected("Archive")))
        self.msg_actions.append(_act("user-trash-symbolic", "Trash", lambda _b: self._move_selected("Trash")))

        ai_menu_btn = Gtk.MenuButton(label="Yu AI")
        ai_menu_btn.add_css_class("mail-tool-btn")
        ai_pop = Gtk.Popover()
        ai_pop_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        ai_pop_box.set_margin_top(6)
        ai_pop_box.set_margin_bottom(6)
        ai_pop_box.set_margin_start(6)
        ai_pop_box.set_margin_end(6)
        for label, kind in (
            ("Summarize", "summarize"),
            ("Smart Reply", "smart_reply"),
            ("Translate to English", "translate_en"),
            ("Translate to Chinese", "translate_zh"),
        ):
            item = Gtk.Button(label=label)
            item.add_css_class("mail-tool-btn")
            item.connect(
                "clicked",
                lambda _b, k=kind, p=ai_pop: (p.popdown(), self._run_ai(k)),
            )
            ai_pop_box.append(item)
        ai_pop.set_child(ai_pop_box)
        ai_menu_btn.set_popover(ai_pop)
        self.msg_actions.append(ai_menu_btn)

        reader_bar.append(self.msg_actions)

        spacer = Gtk.Box()
        spacer.set_hexpand(True)
        reader_bar.append(spacer)

        sep = Gtk.Box()
        sep.add_css_class("mail-divider-v")
        sep.set_size_request(1, 18)
        sep.set_valign(Gtk.Align.CENTER)
        sep.set_margin_start(4)
        sep.set_margin_end(4)
        reader_bar.append(sep)

        reader_bar.append(_make_window_controls(self, self.is_dark, show_minmax=True))
        reader_handle.set_child(reader_bar)
        reader_pane.append(reader_handle)

        div_rh = Gtk.Box()
        div_rh.add_css_class("mail-divider-h")
        reader_pane.append(div_rh)

        # Notice banner (hidden unless error/status)
        self.notice_lbl = Gtk.Label(label="", xalign=0.0)
        self.notice_lbl.set_margin_start(18)
        self.notice_lbl.set_margin_end(18)
        self.notice_lbl.set_margin_top(8)
        self.notice_lbl.set_wrap(True)
        self.notice_lbl.set_visible(False)
        reader_pane.append(self.notice_lbl)

        self.reader_stack = Gtk.Stack()
        self.reader_stack.set_vexpand(True)
        self.reader_stack.set_hexpand(True)

        # Empty state
        empty_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        empty_box.set_halign(Gtk.Align.CENTER)
        empty_box.set_valign(Gtk.Align.CENTER)
        empty_icon = Gtk.Image.new_from_icon_name("mail-unread-symbolic")
        empty_icon.set_pixel_size(40)
        empty_icon.set_opacity(0.28)
        empty_box.append(empty_icon)
        self.reader_stack.add_named(empty_box, "empty")

        # Message view
        msg_scroll_r = Gtk.ScrolledWindow()
        msg_scroll_r.set_vexpand(True)
        msg_scroll_r.set_hexpand(True)
        msg_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        msg_box.set_margin_top(20)
        msg_box.set_margin_bottom(24)
        msg_box.set_margin_start(24)
        msg_box.set_margin_end(24)

        self.subject_lbl = Gtk.Label(label="", xalign=0.0)
        self.subject_lbl.add_css_class("mail-subject")
        self.subject_lbl.set_wrap(True)
        self.subject_lbl.set_selectable(True)
        msg_box.append(self.subject_lbl)

        sender_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        self.avatar_lbl = Gtk.Label(label="?")
        self.avatar_lbl.add_css_class("mail-avatar")
        self.avatar_lbl.set_halign(Gtk.Align.CENTER)
        self.avatar_lbl.set_valign(Gtk.Align.CENTER)

        meta_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        meta_col.set_hexpand(True)
        self.sender_name_lbl = Gtk.Label(label="", xalign=0.0)
        self.sender_name_lbl.add_css_class("mail-folder-title")
        self.sender_name_lbl.set_selectable(True)
        self.sender_detail_lbl = Gtk.Label(label="", xalign=0.0)
        self.sender_detail_lbl.add_css_class("mail-muted")
        self.sender_detail_lbl.set_ellipsize(Pango.EllipsizeMode.END)
        self.sender_detail_lbl.set_selectable(True)
        meta_col.append(self.sender_name_lbl)
        meta_col.append(self.sender_detail_lbl)

        self.date_lbl = Gtk.Label(label="", xalign=1.0)
        self.date_lbl.add_css_class("mail-muted")
        self.date_lbl.set_valign(Gtk.Align.START)

        sender_row.append(self.avatar_lbl)
        sender_row.append(meta_col)
        sender_row.append(self.date_lbl)
        msg_box.append(sender_row)

        # Collapsible AI card
        self.ai_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        self.ai_card.add_css_class("mail-ai-card")
        self.ai_card.set_visible(False)
        ai_head = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        ai_title = Gtk.Label(label="Yu AI", xalign=0.0)
        ai_title.add_css_class("mail-folder-title")
        ai_title.set_hexpand(True)
        ai_close = Gtk.Button()
        ai_close.set_child(Gtk.Image.new_from_icon_name("window-close-symbolic"))
        ai_close.add_css_class("mail-tool-btn")
        ai_close.connect("clicked", lambda _b: self.ai_card.set_visible(False))
        ai_head.append(ai_title)
        ai_head.append(ai_close)
        self.ai_output = Gtk.Label(label="", xalign=0.0)
        self.ai_output.set_wrap(True)
        self.ai_output.set_selectable(True)
        self.ai_card.append(ai_head)
        self.ai_card.append(self.ai_output)
        msg_box.append(self.ai_card)

        div_body = Gtk.Box()
        div_body.add_css_class("mail-divider-h")
        msg_box.append(div_body)

        self.body_view = Gtk.TextView()
        self.body_view.set_editable(False)
        self.body_view.set_cursor_visible(False)
        self.body_view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.body_view.add_css_class("mail-body-view")
        self.body_view.set_vexpand(True)
        msg_box.append(self.body_view)

        # Draft action strip
        self.draft_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.draft_bar.set_visible(False)
        edit_draft_btn = Gtk.Button(label="Edit Draft")
        edit_draft_btn.add_css_class("mail-tool-btn")
        edit_draft_btn.connect("clicked", self._on_edit_draft)
        send_draft_btn = Gtk.Button(label="Send Draft")
        send_draft_btn.add_css_class("mail-primary-btn")
        send_draft_btn.connect("clicked", self._on_send_draft)
        self.draft_bar.append(edit_draft_btn)
        self.draft_bar.append(send_draft_btn)
        msg_box.append(self.draft_bar)

        msg_scroll_r.set_child(msg_box)
        self.reader_stack.add_named(msg_scroll_r, "message")
        self.reader_stack.set_visible_child_name("empty")
        reader_pane.append(self.reader_stack)

        root.append(reader_pane)

    def _set_notice(self, text: str, *, error: bool = False) -> None:
        self.notice_lbl.set_text(text)
        self.notice_lbl.set_visible(bool(text))
        if error:
            self.notice_lbl.add_css_class("mail-status-error")
        else:
            self.notice_lbl.remove_css_class("mail-status-error")

    def refresh_all(self, select_account: str | None = None) -> None:
        def _done(res: Any, err: Exception | None) -> None:
            if err or not isinstance(res, dict) or "error" in res:
                msg = str(err) if err else str((res or {}).get("error", "Failed to load accounts"))
                self._set_notice(msg, error=True)
                return
            self.accounts = list(res.get("accounts") or [])
            labels = [
                f"{a.get('name') or a.get('email')} ({a.get('email')})"
                for a in self.accounts
            ] or ["No accounts"]
            self._suppress_account_signal = True
            self.account_dropdown.set_model(Gtk.StringList.new(labels))
            target = select_account or self.active_account_id
            idx = 0
            if target:
                for i, a in enumerate(self.accounts):
                    if a.get("id") == target:
                        idx = i
                        break
            if self.accounts:
                self.account_dropdown.set_selected(idx)
                self.active_account_id = self.accounts[idx]["id"]
            else:
                self.active_account_id = None
            self._suppress_account_signal = False
            self._load_folders()

        _run_bg(lambda: self.run_fn("accounts", []), _done)

    def _on_account_changed(self, _dd: Gtk.DropDown, _p: Any) -> None:
        if self._suppress_account_signal or not self.accounts:
            return
        idx = self.account_dropdown.get_selected()
        if 0 <= idx < len(self.accounts):
            self.active_account_id = self.accounts[idx]["id"]
            self.active_folder_id = "INBOX"
            self.selected_message = None
            self.reader_stack.set_visible_child_name("empty")
            self.msg_actions.set_visible(False)
            self._load_folders()

    def _load_folders(self) -> None:
        acct = self.active_account_id
        if not acct:
            return

        def _done(res: Any, err: Exception | None) -> None:
            if err or not isinstance(res, dict) or "error" in res:
                return
            self.folders = list(res.get("folders") or [])
            self._suppress_folder_signal = True
            while child := self.folder_list.get_first_child():
                self.folder_list.remove(child)
            selected_row = None
            for f in self.folders:
                row = Gtk.ListBoxRow()
                row._folder = f  # type: ignore[attr-defined]
                box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
                box.append(Gtk.Image.new_from_icon_name(_folder_icon_name(f)))
                lbl = Gtk.Label(label=str(f.get("name") or f.get("id")), xalign=0.0)
                lbl.set_hexpand(True)
                lbl.set_ellipsize(Pango.EllipsizeMode.END)
                box.append(lbl)
                unread = int(f.get("unread_count") or 0)
                if unread > 0:
                    pill = Gtk.Label(label=str(unread))
                    pill.add_css_class("mail-unread-pill")
                    box.append(pill)
                row.set_child(box)
                self.folder_list.append(row)
                if f.get("id") == self.active_folder_id:
                    selected_row = row
            if selected_row is None:
                selected_row = self.folder_list.get_row_at_index(0)
            if selected_row is not None:
                self.folder_list.select_row(selected_row)
                self.active_folder_id = selected_row._folder["id"]  # type: ignore[attr-defined]
                self.folder_title.set_text(str(selected_row._folder.get("name") or self.active_folder_id))  # type: ignore[attr-defined]
            self._suppress_folder_signal = False
            self._load_messages()

        _run_bg(lambda: self.run_fn("folders", ["--account", acct]), _done)

    def _on_folder_selected(self, _lb: Gtk.ListBox, row: Gtk.ListBoxRow | None) -> None:
        if self._suppress_folder_signal or row is None:
            return
        folder = getattr(row, "_folder", None)
        if not folder:
            return
        self.active_folder_id = folder["id"]
        self.folder_title.set_text(str(folder.get("name") or folder["id"]))
        self.selected_message = None
        self.reader_stack.set_visible_child_name("empty")
        self.msg_actions.set_visible(False)
        self._load_messages()

    def _on_unread_toggled(self, btn: Gtk.ToggleButton) -> None:
        self.unread_only = btn.get_active()
        self._load_messages()

    def _on_search_changed(self, entry: Gtk.SearchEntry) -> None:
        self.search_query = entry.get_text().strip()
        self._load_messages()

    def _load_messages(self) -> None:
        acct = self.active_account_id
        if not acct:
            return
        query = self.search_query
        folder = self.active_folder_id
        unread = self.unread_only

        def _work() -> dict[str, Any]:
            if query:
                return self.run_fn("search", ["--account", acct, "--query", query, "--max-results", "50"])
            argv = ["--account", acct, "--folder", folder, "--max-results", "50"]
            if unread:
                argv.append("--unread")
            return self.run_fn("list", argv)

        def _done(res: Any, err: Exception | None) -> None:
            if err or not isinstance(res, dict) or "error" in res:
                return
            self.messages = list(res.get("messages") or [])
            self._suppress_msg_signal = True
            while child := self.msg_list.get_first_child():
                self.msg_list.remove(child)
            for msg in self.messages:
                row = Gtk.ListBoxRow()
                row._msg = msg  # type: ignore[attr-defined]
                outer = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
                dot = Gtk.Box()
                dot.set_valign(Gtk.Align.START)
                dot.set_margin_top(6)
                if msg.get("unread"):
                    dot.add_css_class("mail-dot")
                else:
                    dot.set_size_request(8, 8)
                outer.append(dot)

                col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
                col.set_hexpand(True)
                top = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
                sender_name, _ = _parse_sender(str(msg.get("from") or msg.get("sender") or ""))
                s_lbl = Gtk.Label(label=sender_name, xalign=0.0)
                s_lbl.set_hexpand(True)
                s_lbl.set_ellipsize(Pango.EllipsizeMode.END)
                if msg.get("unread"):
                    s_lbl.add_css_class("mail-folder-title")
                d_lbl = Gtk.Label(label=_short_date(str(msg.get("date") or "")), xalign=1.0)
                d_lbl.add_css_class("mail-muted")
                top.append(s_lbl)
                top.append(d_lbl)
                col.append(top)

                subj = Gtk.Label(label=str(msg.get("subject") or "(No subject)"), xalign=0.0)
                subj.set_ellipsize(Pango.EllipsizeMode.END)
                col.append(subj)

                snip = Gtk.Label(label=str(msg.get("snippet") or ""), xalign=0.0)
                snip.add_css_class("mail-muted")
                snip.set_ellipsize(Pango.EllipsizeMode.END)
                col.append(snip)

                outer.append(col)
                row.set_child(outer)
                self.msg_list.append(row)
            self._suppress_msg_signal = False

        _run_bg(_work, _done)

    def _on_message_selected(self, _lb: Gtk.ListBox, row: Gtk.ListBoxRow | None) -> None:
        if self._suppress_msg_signal or row is None:
            return
        msg = getattr(row, "_msg", None)
        if not msg or not self.active_account_id:
            return
        acct = self.active_account_id
        mid = msg["id"]
        self.ai_card.set_visible(False)

        def _done(res: Any, err: Exception | None) -> None:
            if err or not isinstance(res, dict) or "error" in res:
                return
            full = res.get("message") or res
            self.selected_message = full
            self._show_message(full)

        _run_bg(lambda: self.run_fn("read", ["--account", acct, "--id", mid]), _done)

    def _show_message(self, msg: dict[str, Any]) -> None:
        self.subject_lbl.set_text(str(msg.get("subject") or "(No subject)"))
        sender_raw = str(msg.get("from") or msg.get("sender") or "")
        name, addr = _parse_sender(sender_raw)
        self.avatar_lbl.set_text((name[:1] or "?").upper())
        self.sender_name_lbl.set_text(name)
        to_val = msg.get("to") or msg.get("recipients") or ""
        if isinstance(to_val, list):
            to_val = ", ".join(str(x) for x in to_val)
        detail = f"{addr}  →  {to_val}" if addr else str(to_val)
        self.sender_detail_lbl.set_text(detail)
        self.date_lbl.set_text(_short_date(str(msg.get("date") or "")))
        self.body_view.get_buffer().set_text(str(msg.get("body") or msg.get("snippet") or ""))

        is_draft = self.active_folder_id == "Drafts"
        self.draft_bar.set_visible(is_draft)
        self.msg_actions.set_visible(True)
        self.reader_stack.set_visible_child_name("message")

    def _on_sync(self, _b: Gtk.Button) -> None:
        acct = self.active_account_id
        if not acct:
            return
        self.sync_btn.set_sensitive(False)
        self._set_notice("")

        def _done(res: Any, err: Exception | None) -> None:
            self.sync_btn.set_sensitive(True)
            if err or (isinstance(res, dict) and "error" in res):
                msg = str(err) if err else str(res.get("error"))
                self._set_notice(msg, error=True)
                return
            self._load_folders()

        _run_bg(lambda: self.run_fn("sync", ["--account", acct]), _done)

    def _on_reply(self, _b: Gtk.Button) -> None:
        if not self.selected_message:
            return
        _, addr = _parse_sender(str(self.selected_message.get("from") or self.selected_message.get("sender") or ""))
        subj = str(self.selected_message.get("subject") or "")
        if not subj.lower().startswith("re:"):
            subj = f"Re: {subj}"
        ComposeWindow(self, is_dark=self.is_dark, to=addr, subject=subj).present()

    def _on_forward(self, _b: Gtk.Button) -> None:
        if not self.selected_message:
            return
        subj = str(self.selected_message.get("subject") or "")
        if not subj.lower().startswith("fwd:"):
            subj = f"Fwd: {subj}"
        body = f"\n\n--- Forwarded ---\n{self.selected_message.get('body') or ''}"
        ComposeWindow(self, is_dark=self.is_dark, subject=subj, body=body).present()

    def _move_selected(self, dest_folder: str) -> None:
        if not self.selected_message or not self.active_account_id:
            return
        acct = self.active_account_id
        mid = self.selected_message["id"]

        def _done(res: Any, err: Exception | None) -> None:
            if err or (isinstance(res, dict) and "error" in res):
                self._set_notice(str(err or res.get("error")), error=True)
                return
            self.selected_message = None
            self.reader_stack.set_visible_child_name("empty")
            self.msg_actions.set_visible(False)
            self._load_folders()

        _run_bg(lambda: self.run_fn("move", ["--account", acct, "--id", mid, "--folder", dest_folder]), _done)

    def _on_edit_draft(self, _b: Gtk.Button) -> None:
        if not self.selected_message:
            return
        to_val = self.selected_message.get("to") or self.selected_message.get("recipients") or ""
        if isinstance(to_val, list):
            to_val = ", ".join(str(x) for x in to_val)
        ComposeWindow(
            self,
            is_dark=self.is_dark,
            to=str(to_val),
            subject=str(self.selected_message.get("subject") or ""),
            body=str(self.selected_message.get("body") or ""),
            draft_id=self.selected_message.get("id"),
        ).present()

    def _on_send_draft(self, _b: Gtk.Button) -> None:
        if not self.selected_message or not self.active_account_id:
            return
        acct = self.active_account_id
        mid = self.selected_message["id"]

        def _done(res: Any, err: Exception | None) -> None:
            if err or (isinstance(res, dict) and "error" in res):
                self._set_notice(str(err or res.get("error")), error=True)
                return
            self.selected_message = None
            self.reader_stack.set_visible_child_name("empty")
            self._load_folders()

        _run_bg(lambda: self.run_fn("draft_send", ["--account", acct, "--id", mid, "--confirm"]), _done)

    def _run_ai(self, kind: str) -> None:
        if not self.selected_message:
            return
        body = str(self.selected_message.get("body") or self.selected_message.get("snippet") or "")
        subject = str(self.selected_message.get("subject") or "")
        sender = str(self.selected_message.get("from") or self.selected_message.get("sender") or "")
        self.ai_output.set_text("Thinking...")
        self.ai_card.set_visible(True)

        def _work() -> dict[str, Any]:
            if kind == "summarize":
                return ai_helpers.summarize(subject=subject, sender=sender, body=body)
            if kind == "smart_reply":
                return ai_helpers.smart_reply(subject=subject, sender=sender, body=body)
            target = "English" if kind == "translate_en" else "Simplified Chinese"
            return ai_helpers.translate(text=body, target=target)

        def _done(res: Any, err: Exception | None) -> None:
            if err or not isinstance(res, dict) or "error" in res:
                msg = str(err) if err else str((res or {}).get("error", "AI request failed"))
                self.ai_output.set_text(msg)
                return
            if kind == "summarize":
                parts = []
                if res.get("summary"):
                    parts.append(str(res["summary"]))
                for item in res.get("action_items") or []:
                    parts.append(f"• {item}")
                self.ai_output.set_text("\n".join(parts) or str(res))
            elif kind == "smart_reply":
                replies = res.get("replies") or []
                lines = []
                for r in replies:
                    if isinstance(r, dict):
                        lines.append(f"• {r.get('label', '')}: {r.get('body', '')}")
                    else:
                        lines.append(f"• {r}")
                self.ai_output.set_text("\n\n".join(lines) or str(res))
            else:
                self.ai_output.set_text(str(res.get("translated") or res.get("text") or res))

        _run_bg(_work, _done)


def launch(args: list[str] | None = None, *, run_fn: Any = None) -> dict[str, Any]:
    """Start the native GTK4/Libadwaita Email application."""
    _ = args
    if run_fn is None:
        import main as mail_main

        run_fn = mail_main.run

    app = Adw.Application(application_id=APP_ID, flags=Gio.ApplicationFlags.FLAGS_NONE)

    def _on_activate(application: Adw.Application) -> None:
        existing = application.get_active_window()
        if existing is not None:
            existing.present()
            return
        win = MailWindow(application, run_fn)
        win.present()

    app.connect("activate", _on_activate)
    app.run(None)
    return {"launched": True, "app_id": APP_ID}
