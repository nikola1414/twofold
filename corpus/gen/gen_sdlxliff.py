"""Generate the synthetic SDLXLIFF corpus. Run: python corpus/gen/gen_sdlxliff.py
Hand-written to the published SDLXLIFF shape; no Trados output or SDK files are used.
Writes exact bytes (BOM, CRLF) so every file is reproducible."""
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "synthetic" / "sdlxliff"


def doc(units, nl="\n", bom=False):
    head = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<xliff xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2" sdl:version="1.0" '
        'xmlns="urn:oasis:names:tc:xliff:document:1.2">\n'
        '<file original="C:\\work\\doc.docx" datatype="x-sdlfilterframework2" source-language="en-US" target-language="de-DE">\n'
        '<header><file-info xmlns="http://sdl.com/FileTypes/SdlXliff/1.0"><value key="SDL:FileId">00000000-0000-0000-0000-000000000001</value></file-info></header>\n'
        "<body>\n"
    )
    tail = "</body>\n</file>\n</xliff>"
    text = (head + "".join(units) + tail).replace("\n", nl)
    return ("\ufeff" if bom else "") + text


def seg_def(mid, conf=None, locked=False, extra="", children=""):
    a = f' id="{mid}"'
    if locked:
        a += ' locked="true"'
    if conf:
        a += f' conf="{conf}"'
    a += extra
    if children:
        return f"<sdl:seg{a}>{children}</sdl:seg>"
    return f"<sdl:seg{a} />"


def tu(uid, segs, target_wrap=("", ""), source_wrap=("", "")):
    """segs: list of (mid, source, target or None for empty mrk, seg_def)."""
    src = "".join(s[1] for s in segs)
    seg_src = "".join(f'<mrk mtype="seg" mid="{s[0]}">{s[1]}</mrk>' for s in segs)
    tgt = "".join(
        f'<mrk mtype="seg" mid="{s[0]}" />' if s[2] is None else f'<mrk mtype="seg" mid="{s[0]}">{s[2]}</mrk>'
        for s in segs
    )
    defs = "".join(s[3] for s in segs)
    return (
        f'<trans-unit id="{uid}">\n'
        f"<source>{source_wrap[0]}{src}{source_wrap[1]}</source>\n"
        f"<seg-source>{source_wrap[0]}{seg_src}{source_wrap[1]}</seg-source>\n"
        f"<target>{target_wrap[0]}{tgt}{target_wrap[1]}</target>\n"
        f"<sdl:seg-defs>{defs}</sdl:seg-defs>\n"
        "</trans-unit>\n"
    )


G = ('<g id="7">', "</g>")

FILES = {
    "01-conf-levels.sdlxliff": doc([
        tu("u1", [("1", "Not translated.", None, seg_def("1"))]),
        tu("u2", [("2", "Draft text.", "Entwurf.", seg_def("2", "Draft"))]),
        tu("u3", [("3", "Translated text.", "Uebersetzt.", seg_def("3", "Translated", extra=' origin="interactive"'))]),
        tu("u4", [("4", "Approved.", "Genehmigt.", seg_def("4", "ApprovedTranslation", extra=' percent="100" origin="tm"'))]),
        tu("u5", [("5", "Signed off.", "Abgezeichnet.", seg_def("5", "ApprovedSignOff"))]),
        tu("u6", [("6", "Rejected.", "Abgelehnt.", seg_def("6", "RejectedTranslation"))]),
    ]),
    "02-multi-segment.sdlxliff": doc([
        tu("u1", [
            ("1", "First sentence. ", "Erster Satz. ", seg_def("1", "Translated")),
            ("2", "Second sentence. ", None, seg_def("2")),
            ("3", "Third with 1,000.5 units.", "Dritter mit 1.000,5 Einheiten.", seg_def("3", "Draft")),
        ]),
    ]),
    "03-tags-locked.sdlxliff": doc([
        tu("u1", [("1", 'Click <x id="1"/> <g id="2">here</g>.', 'Klicken Sie <x id="1"/> <g id="2">hier</g>.', seg_def("1", "Translated"))], target_wrap=G, source_wrap=G),
        tu("u2", [("2", "Locked segment.", "Gesperrt.", seg_def("2", "ApprovedSignOff", locked=True))]),
        tu("u3", [("3", "Has history.", "Mit Verlauf.", seg_def("3", "Translated", children='<sdl:value key="created_by">tester</sdl:value><sdl:value key="modified_on">01/02/2026 10:00:00</sdl:value>'))]),
    ]),
    "04-crlf-bom.sdlxliff": doc([
        tu("u1", [("1", "Windows file with BOM.", None, seg_def("1"))]),
        tu("u2", [("2", "Second.", "Zweiter.", seg_def("2", "Draft"))]),
    ], nl="\r\n", bom=True),
}

OUT.mkdir(parents=True, exist_ok=True)
for name, text in FILES.items():
    (OUT / name).write_bytes(text.encode("utf-8"))
print(f"wrote {len(FILES)} files to {OUT}")
