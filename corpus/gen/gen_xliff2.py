"""Generate the synthetic XLIFF 2.x corpus. Run: python corpus/gen/gen_xliff2.py
Writes exact bytes (BOM, CRLF) so every file is reproducible."""
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "synthetic" / "xliff2"


def doc(units, version="2.0", nl="\n", bom=False):
    ns = "urn:oasis:names:tc:xliff:document:" + version
    head = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<xliff xmlns="{ns}" version="{version}" srcLang="en-US" trgLang="fr-FR">\n'
        ' <file id="f1" original="ui.json">\n'
    )
    text = (head + "".join(units) + " </file>\n</xliff>\n").replace("\n", nl)
    return ("﻿" if bom else "") + text


def unit(uid, body, attrs=""):
    return f'  <unit id="{uid}"{attrs}>\n{body}  </unit>\n'


def seg(source, target=None, attrs="", empty_target=False):
    t = ""
    if empty_target:
        t = "     <target/>\n"
    elif target is not None:
        t = f"     <target>{target}</target>\n"
    return f"   <segment{attrs}>\n     <source>{source}</source>\n{t}   </segment>\n"


FILES = {
    "01-states.xlf": doc([
        unit("u1", seg("New text.", attrs=' id="s1" state="initial"')),
        unit("u2", seg("Translated.", "Traduit.", ' id="s1" state="translated"')),
        unit("u3", seg("Reviewed.", "Revu.", ' id="s1" state="reviewed"')),
        unit("u4", seg("Final.", "Final.", ' id="s1" state="final"')),
        unit("u5", seg("No state, has target.", "Pas d'etat.", ' id="s1"')),
        unit("u6", seg("Empty target element.", attrs=' id="s1"', empty_target=True)),
        unit("u7", seg("Tool substate kept on read.", "Sous-etat.", ' id="s1" state="translated" subState="acme:checked"')),
    ]),
    "02-multi-segment.xlf": doc([
        unit("u1",
             seg("First sentence.", "Premiere phrase.", ' id="s1" state="translated"')
             + "   <ignorable>\n     <source> </source>\n   </ignorable>\n"
             + seg("Second, no target.", attrs=' id="s2"')
             + seg("Third has no id: 1,000.5 units.", "Troisieme : 1 000,5 unites.")),
    ]),
    "03-inline-locked.xlf": doc([
        unit("u1",
             "   <notes>\n     <note category=\"context\">Button label.</note>\n   </notes>\n"
             "   <originalData>\n     <data id=\"d1\">&lt;b&gt;</data>\n     <data id=\"d2\">&lt;/b&gt;</data>\n   </originalData>\n"
             + seg('Click <pc id="1" dataRefStart="d1" dataRefEnd="d2">here</pc> <ph id="2"/> now.',
                   'Cliquez <pc id="1" dataRefStart="d1" dataRefEnd="d2">ici</pc> <ph id="2"/> maintenant.',
                   ' id="s1" state="translated"')),
        unit("u2", seg('Split <sc id="3"/>bold<ec startRef="3"/> and <mrk id="m1" type="term">term</mrk>.',
                       attrs=' id="s1"')),
        unit("u3", seg("Do not translate.", "Do not translate.", ' id="s1" state="final"'), attrs=' translate="no"'),
        unit("u4", seg("A &amp; B &lt; C é\U0001F600", attrs=' id="s1"')),
    ]),
    "04-v21-crlf-bom.xlf": doc([
        unit("u1", seg("Windows file, version 2.1.", "Fichier Windows.", ' id="s1" state="translated"')),
        unit("u2", seg("Second.", attrs=' id="s1"')),
    ], version="2.1", nl="\r\n", bom=True),
}

OUT.mkdir(parents=True, exist_ok=True)
for name, text in FILES.items():
    (OUT / name).write_bytes(text.encode("utf-8"))
print(f"wrote {len(FILES)} files to {OUT}")
