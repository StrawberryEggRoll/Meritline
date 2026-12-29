"""Isolated, muted WebKitGTK renderer. No temporary HTML or desktop overlay.
stdin: one JSON header line followed by UTF-8 HTML until EOF.
stdout: repeated little-endian MLTF/w/h/length followed by premultiplied BGRA.
Only nonempty frames are sent; process exit marks completion.
"""
import json
import re
import struct
import sys
import time

STAGE = "bootstrap"

def main():
    global STAGE
    STAGE = "load-gtk"
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("WebKit2", "4.1")
    gi.require_foreign("cairo")
    from gi.repository import Gtk, WebKit2, GLib, Gdk
    import cairo

    STAGE = "parse-input"
    data = sys.stdin.buffer
    header = json.loads(data.readline(32768))
    html = data.read(24 * 1024 * 1024 + 1)
    if not html or len(html) > 24 * 1024 * 1024:
        raise ValueError("invalid renderer size")
    w, h = header["width"], header["height"]
    if (w, h) not in ((672, 294), (554, 100), (680, 136)):
        raise ValueError("invalid dimensions")
    p = header["payload"]
    STAGE = "initialize-display"
    if not Gtk.init_check()[0]:
        raise RuntimeError("no GTK display")
    # All resources are embedded in the authorized HTML. No network resources,
    # navigation, local file access, or browser permission requests.
    csp = ('<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; '
           'script-src \'unsafe-inline\' \'unsafe-eval\' data: blob:; '
           'style-src \'unsafe-inline\' data:; img-src data: blob:; '
           'font-src data: blob:; media-src data: blob:; '
           'connect-src \'none\'; frame-src \'none\'; object-src \'none\'; '
           'base-uri \'none\'; form-action \'none\'">')
    STAGE = "prepare-document"
    doc = html.decode("utf-8-sig")
    doc, count = re.subn(r'<head(?:\s[^>]*)?>', lambda m: m.group(0) + csp,
                         doc, count=1, flags=re.I)
    if not count:
        # Some authorized renderers use an HTML fragment with no explicit <head>.
        doc, count = re.subn(r'<html(?:\s[^>]*)?>',
                             lambda m: m.group(0) + '<head>' + csp + '</head>',
                             doc, count=1, flags=re.I)
        if not count:
            doc = '<!doctype html><html><head>' + csp + '</head><body>' + doc + '</body></html>'
    STAGE = "create-webkit"
    context = WebKit2.WebContext.new_ephemeral()
    view = WebKit2.WebView.new_with_context(context)
    settings = view.get_settings()
    settings.set_hardware_acceleration_policy(WebKit2.HardwareAccelerationPolicy.NEVER)
    settings.set_enable_write_console_messages_to_stdout(False)
    view.set_is_muted(True)
    bg = Gdk.RGBA(0, 0, 0, 0)
    view.set_background_color(bg)
    window = Gtk.OffscreenWindow()
    window.set_default_size(w, h)
    view.set_size_request(w, h)
    window.add(view)
    window.show_all()
    started = False
    pending = False
    end = 0.0
    boot = time.monotonic()
    finished = False
    frames = 0
    out = sys.stdout.buffer

    def quit_host():
        nonlocal finished
        finished = True
        Gtk.main_quit()

    def policy(_view, decision, kind):
        if kind == WebKit2.PolicyDecisionType.NEW_WINDOW_ACTION:
            decision.ignore()
            return True
        if kind == WebKit2.PolicyDecisionType.NAVIGATION_ACTION:
            uri = decision.get_navigation_action().get_request().get_uri()
            if uri not in ("about:blank", "https://meritline.invalid/renderer.html"):
                decision.ignore()
                return True
        return False

    def fail(*_):
        quit_host()
        return True

    def played(v, result, *_):
        nonlocal started, end
        try:
            value = v.run_javascript_finish(result).get_js_value()
            duration = value.to_double()
            if not 0 < duration <= 25000:
                quit_host()
                return
            started = True
            end = time.monotonic() + duration / 1000.0 + 0.15
        except Exception:
            quit_host()

    def check_loaded(v, result, *_):
        try:
            value = v.run_javascript_finish(result).get_js_value()
            if not value.to_boolean():
                GLib.timeout_add(100, probe)
                return
            js = ("(()=>{const p=" + json.dumps(p, ensure_ascii=True) +
                  ";if(p.style==='xbox'&&typeof window.meritlineXboxCorner==='function')"
                  "window.meritlineXboxCorner(p.corner);"
                  "return window.meritlinePlay(p);})()")
            v.run_javascript(js, None, played, None)
        except Exception:
            quit_host()

    def probe():
        if finished:
            return False
        view.run_javascript("typeof window.meritlinePlay === 'function'", None, check_loaded, None)
        return False

    def loaded(_v, event):
        if event == WebKit2.LoadEvent.FINISHED:
            GLib.timeout_add(50, probe)

    def snapshot(v, result, *_):
        nonlocal pending, frames
        pending = False
        if finished:
            return
        try:
            rendered = v.get_snapshot_finish(result)
            surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
            cr = cairo.Context(surface)
            cr.set_operator(cairo.OPERATOR_SOURCE)
            # GTK scale factors may differ; normalize to the protocol size.
            if isinstance(rendered, cairo.ImageSurface):
                cr.scale(w / rendered.get_width(), h / rendered.get_height())
            cr.set_source_surface(rendered, 0, 0)
            cr.paint()
            surface.flush()
            raw = bytes(surface.get_data())
            if surface.get_stride() != w * 4:
                raise ValueError("unexpected stride")
            if any(raw[3::4]):
                out.write(struct.pack("<4sIII", b"MLTF", w, h, len(raw)))
                out.write(raw)
                out.flush()
                frames += 1
        except Exception:
            quit_host()

    def tick():
        nonlocal pending
        now = time.monotonic()
        if finished:
            return False
        if (not started and now - boot > 6.0) or (started and now >= end):
            quit_host()
            return False
        if started and not pending:
            pending = True
            view.get_snapshot(WebKit2.SnapshotRegion.VISIBLE,
                              WebKit2.SnapshotOptions.TRANSPARENT_BACKGROUND,
                              None, snapshot, None)
        return True

    view.connect("decide-policy", policy)
    view.connect("permission-request", lambda _v, r: (r.deny(), True)[1])
    view.connect("web-process-terminated", fail)
    view.connect("load-failed", fail)
    view.connect("load-changed", loaded)
    STAGE = "load-renderer"
    view.load_html(doc, "https://meritline.invalid/renderer.html")
    GLib.timeout_add(50, tick)
    Gtk.main()
    STAGE = "renderer-finished"
    window.destroy()
    if not frames:
        raise RuntimeError("no renderer frame")

if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        # Static phase + exception class only; do not expose private renderer content.
        print(f"WEB183 helper failure {STAGE}: {type(exc).__name__}", file=sys.stderr)
        # Stable exit codes for the Rust parent; no raw stderr or HTML is logged.
        sys.exit({
            "load-gtk": 10,
            "initialize-display": 11,
            "parse-input": 12,
            "prepare-document": 12,
            "create-webkit": 13,
            "load-renderer": 14,
            "renderer-finished": 14,
        }.get(STAGE, 2))
