"""Render synthetic original content or authorized local renderer inputs.
Print only pass/fail metadata, never HTML or pixel content."""
import argparse
import json
import pathlib
import struct
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent
FIXTURE = b"""<!doctype html><html><head><style>
body {margin:0;background:transparent}
#box {position:absolute;left:50px;top:20px;width:120px;height:40px;background:#3178b4;color:white}
</style></head><body><div id="box">test</div><script>
window.meritlinePlay = p => {document.querySelector('#box').textContent=p.title;return 1800};
window.meritlineXboxCorner = c => {};
</script></body></html>"""

def test(style, grade, w, h, html, fixture):
    header = {"width": w, "height": h, "payload": {
        "style": style, "variant": grade, "grade": grade, "title": "Configurações",
        "description": "Renderer test", "score": 10, "duration": 3,
        "language": "pt-BR", "corner": "top-right", "requestId": "1"}}
    packet = json.dumps(header).encode() + b"\n" + html
    proc = subprocess.Popen(["/usr/bin/python3", "-I", "-u", str(ROOT / "toast_host.py")],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    # Send payload before frame output starts; monitor process via timeout in CI.
    proc.stdin.write(packet)
    proc.stdin.close()
    count = 0
    try:
        while True:
            head = proc.stdout.read(16)
            if not head:
                break
            if len(head) != 16 or struct.unpack("<4sIII", head) != (b"MLTF", w, h, w*h*4):
                raise RuntimeError("invalid frame header")
            raw = proc.stdout.read(w*h*4)
            if len(raw) != w*h*4:
                raise RuntimeError("truncated frame")
            alpha = raw[3::4]
            if any(alpha) and (not fixture or 0 in alpha and 255 in alpha):
                count += 1
        if proc.wait(timeout=5) != 0 or count < 2:
            raise RuntimeError("no animated visible frames")
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
    print(f"WEB183 {style}: {count} visible frames")

if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--authorized", action="store_true")
    args = ap.parse_args()
    for style, grade, w, h in [("xbox","normal",672,294),("ps4","bronze",554,100),("ps5","bronze",680,136)]:
        name = "xbox-renderer.html" if style == "xbox" else "playstation-renderer.html"
        html = pathlib.Path("private-assets/web", name).read_bytes() if args.authorized else FIXTURE
        try:
            test(style, grade, w, h, html, not args.authorized)
        except Exception:
            sys.exit(f"WEB183 {style}: smoke test failed")
