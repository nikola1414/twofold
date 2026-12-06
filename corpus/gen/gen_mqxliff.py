"""Generate the synthetic MQXLIFF corpus. Run: python corpus/gen/gen_mqxliff.py
Hand-written to the public MQXLIFF shape (XLIFF 1.2 plus mq: attributes); no memoQ output.
Writes exact bytes (BOM, CRLF) so every file is reproducible."""
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "synthetic" / "mqxliff"


def doc(units, nl="\n", bom=False):
    head = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:mq="MQXliff" version="1.2">\n'
        ' <file original="manual.docx" source-language="eng" target-language="ger" datatype="x-docx" mq:id="00000000-0000-0000-0000-000000000003">\n'
        "  <body>\n"
    )
    text = (head + "".join(units) + "  </body>\n </file>\n</xliff>").replace("\n", nl)
    return ("﻿" if bom else "") + text


def tu(uid, source, target=None, status=None, extra=""):
    a = f' id="{uid}"'
    if status:
        a += f' mq:status="{status}"'
    a += ' mq:segmentguid="00000000-0000-0000-0000-0000000000{:02d}"'.format(uid) + extra
    t = "" if target is None else f'    <target xml:space="preserve">{target}</target>\n'
    return f'   <trans-unit{a}>\n    <source xml:space="preserve">{source}</source>\n{t}   </trans-unit>\n'


FILES = {
    "01-statuses.mqxliff": doc([
        tu(1, "Not started.", "", "NotStarted"),
        tu(2, "Being edited.", "In Bearbeitung.", "Editing"),
        tu(3, "Pretranslated.", "Vorübersetzt.", "Pretranslated", ' mq:percent="100" mq:translatorcommitmatchrate="100"'),
        tu(4, "Confirmed.", "Bestätigt.", "ManuallyConfirmed"),
        tu(5, "Reviewed.", "Geprüft.", "Reviewer1Confirmed"),
        tu(6, "Rejected.", "Abgelehnt.", "Rejected"),
        tu(7, "No status, no target."),
    ]),
    "02-tags-locked.mqxliff": doc([
        tu(1, 'Press <bpt id="1" ctype="bold">{}</bpt>Save<ept id="1">{}</ept> <ph id="2">{tab}</ph> now.',
           'Drücken Sie <bpt id="1" ctype="bold">{}</bpt>Speichern<ept id="1">{}</ept> <ph id="2">{tab}</ph> jetzt.',
           "ManuallyConfirmed"),
        tu(2, "Locked segment.", "Gesperrtes Segment.", "Reviewer1Confirmed", ' mq:locked="locked"'),
        tu(3, "Number 1,000.5 here.", "Zahl 1.000,5 hier.", "Editing"),
    ]),
    "03-crlf-bom.mqxliff": doc([
        tu(1, "Windows file.", "Windows-Datei.", "ManuallyConfirmed"),
        tu(2, "Empty target.", "", "NotStarted"),
    ], nl="\r\n", bom=True),
}

OUT.mkdir(parents=True, exist_ok=True)
for name, text in FILES.items():
    (OUT / name).write_bytes(text.encode("utf-8"))
print(f"wrote {len(FILES)} files to {OUT}")
