"""Build-only download. Never print URLs, token, or private HTML."""
import os
import pathlib
import re
import subprocess
import tempfile
import zipfile

def main():
    url = os.environ.get("RENDERER_ASSETS_URL", "")
    token = os.environ.get("RENDERER_ASSETS_TOKEN", "")
    if not re.fullmatch(r"https://api\.github\.com/repos/iamdopamine/Meritline-Assets/releases/assets/[0-9]+", url, re.I) or not token:
        raise RuntimeError("authorized GitHub release asset secrets missing/invalid")
    target = pathlib.Path("private-assets/web")
    target.mkdir(parents=True, exist_ok=True)
    # curl never forwards Authorization to another origin on normal redirects.
    # Feed headers via stdin rather than the process argument list.
    with tempfile.TemporaryDirectory() as directory:
        archive = pathlib.Path(directory) / "renderers.zip"
        subprocess.run(["curl", "--fail", "--silent", "--location", "--proto", "=https",
                        "--proto-redir", "=https", "--max-redirs", "4", "--max-time", "120",
                        "--max-filesize", str(50*1024*1024), "--header", "@-",
                        "--output", str(archive), url],
                       input=f"Authorization: Bearer {token}\nAccept: application/octet-stream\n",
                       text=True, check=True)
        with zipfile.ZipFile(archive) as z:
            for name in ("playstation-renderer.html", "xbox-renderer.html"):
                matches = [i for i in z.infolist() if not i.is_dir()
                           and pathlib.PurePosixPath(i.filename.replace("\\", "/")).name == name]
                if len(matches) != 1 or not 0 < matches[0].file_size <= 24*1024*1024:
                    raise RuntimeError("renderer missing, duplicate, or oversized")
                contents = z.read(matches[0])
                dest = target / name
                if dest.is_symlink():
                    raise RuntimeError("unexpected symlink")
                dest.write_bytes(contents)
    print("Authorized Linux renderer inputs prepared.")

if __name__ == "__main__":
    try:
        main()
    except Exception:
        raise SystemExit("Authorized renderer download failed; check the existing Actions secrets.")
