"""Generate a synthetic SDLPPX-shaped package. Run after gen_sdlxliff.py:
    python corpus/gen/gen_pkg.py
Layout follows the public package shape (project file + per-language folders).
The .sdlproj is a minimal stand-in, not a Trados file. Fixed timestamps keep it reproducible."""
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "synthetic"
OUT = ROOT / "pkg"
OUT.mkdir(parents=True, exist_ok=True)
T = (2026, 1, 2, 10, 0, 0)

PROJ = b'<?xml version="1.0" encoding="utf-8"?>\r\n<Project Guid="00000000-0000-0000-0000-000000000002" PackageType="ProjectPackage">\r\n  <LanguageDirections><LanguageDirection SourceLanguageCode="en-US" TargetLanguageCode="de-DE" /></LanguageDirections>\r\n</Project>\r\n'


def add(z, name, data, method):
    info = zipfile.ZipInfo(name, date_time=T)
    info.compress_type = method
    info.external_attr = 0o644 << 16
    z.writestr(info, data)


with zipfile.ZipFile(OUT / "sample.sdlppx", "w") as z:
    z.comment = b"synthetic test package"
    add(z, "sample.sdlproj", PROJ, zipfile.ZIP_DEFLATED)
    d = zipfile.ZipInfo("de-DE/", date_time=T)
    d.external_attr = 0o40755 << 16 | 0x10
    z.writestr(d, b"")
    for f in sorted((ROOT / "sdlxliff").glob("*.sdlxliff")):
        add(z, f"de-DE/{f.name}", f.read_bytes(), zipfile.ZIP_DEFLATED)
    # A stored (uncompressed) entry and a non-ASCII name.
    add(z, "en-US/readme.txt", b"stored entry\n", zipfile.ZIP_STORED)
    add(z, "de-DE/Glossar übersicht.txt", "überall\n".encode(), zipfile.ZIP_DEFLATED)
print("wrote", OUT / "sample.sdlppx")
