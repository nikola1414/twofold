"""Generate the synthetic TMX 1.4b corpus. Run: python corpus/gen/gen_tmx.py
Writes exact bytes (BOM, CRLF) so every file is reproducible."""
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "synthetic" / "tmx"


def doc(tus, srclang="en-US", nl="\n", bom=False):
    text = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<tmx version="1.4">\n'
        f' <header creationtool="gen_tmx.py" creationtoolversion="1" segtype="sentence"'
        f' o-tmf="synthetic" adminlang="en-US" srclang="{srclang}" datatype="plaintext"/>\n'
        " <body>\n" + "".join(tus) + " </body>\n</tmx>\n"
    ).replace("\n", nl)
    return ("﻿" if bom else "") + text


def tu(tuvs, attrs="", props=""):
    body = "".join(f'   <tuv xml:lang="{lang}"><seg>{seg}</seg></tuv>\n' for lang, seg in tuvs)
    return f"  <tu{attrs}>\n{props}{body}  </tu>\n"


def prop(kind, value):
    return f'   <prop type="{kind}">{value}</prop>\n'


FILES = {
    "01-basic.tmx": doc([
        tu([("en-US", "Hello world."), ("de-DE", "Hallo Welt.")],
           ' tuid="1" creationdate="20240115T120000Z"',
           prop("x-client", "Acme") + prop("x-domain", "UI")),
        tu([("en-US", "Save &amp; close"), ("de-DE", "Speichern &amp; schließen")],
           ' changedate="20240301T080000Z" creationdate="20240201T080000Z"'),
        tu([("en-US", "Price: 1,000.50 EUR &lt;net&gt;"), ("de-DE", "Preis: 1.000,50 EUR &lt;netto&gt;")],
           "", prop("client", "Globex") + prop("domain", "Legal")),
        tu([("en-US", "No target here.")]),
        tu([("de-DE", "Nur Ziel."), ("en-US", "Target first, source second.")]),
    ]),
    "02-tags.tmx": doc([
        tu([("en-US", 'Click <bpt i="1" x="1">&lt;b&gt;</bpt>here<ept i="1">&lt;/b&gt;</ept> now.'),
            ("fr-FR", 'Cliquez <bpt i="1" x="1">&lt;b&gt;</bpt>ici<ept i="1">&lt;/b&gt;</ept> maintenant.')]),
        tu([("en-US", 'Line<ph x="2" type="lb">&lt;br/&gt;</ph>break and <it pos="begin" x="3">&lt;i&gt;</it>open'),
            ("fr-FR", 'Saut<ph x="2" type="lb">&lt;br/&gt;</ph>de ligne et <it pos="begin" x="3">&lt;i&gt;</it>ouvert')]),
        tu([("en-US", "Footnote<ph x=\"4\">{1}<sub>note text</sub></ph> end."),
            ("fr-FR", "Note<ph x=\"4\">{1}<sub>texte</sub></ph> fin.")]),
        tu([("en-US", "Unicode: café 中文 \U0001F600"), ("fr-FR", "Unicode : café 中文 \U0001F600")]),
        tu([("en-US", "CDATA <![CDATA[<raw> & stuff]]> kept"), ("fr-FR", "CDATA <![CDATA[<brut>]]> garde")]),
    ], srclang="en-US"),
    "03-multilang.tmx": doc([
        tu([("en", "Open the file."), ("de", "Datei öffnen."), ("fr", "Ouvrez le fichier.")]),
        tu([("en", "Close."), ("de", "Schließen.")]),
    ], srclang="*all*"),
    "04-crlf-bom.tmx": doc([
        tu([("en-GB", "Windows file with BOM."), ("sr-Latn-RS", "Windows fajl sa BOM.")]),
        tu([("en-GB", "Second   entry\twith  spaces."), ("sr-Latn-RS", "Drugi unos.")]),
    ], srclang="en-GB", nl="\r\n", bom=True),
    "08-lang-variants.tmx": doc([
        tu([("en-GB", "Colour settings."), ("de-DE", "Farbeinstellungen.")]),
        tu([("en", "Plain English tag."), ("fr-FR", "Balise anglaise simple.")]),
        tu([("de-DE", "Kein Englisch."), ("fr-FR", "Pas d'anglais.")]),
        tu([("en-US", "Source only.")]),
        tu([("EN-us", "Case differs."), ("de-DE", "Andere Schreibung.")]),
    ], srclang="en-US"),
}

OUT.mkdir(parents=True, exist_ok=True)
for name, text in FILES.items():
    (OUT / name).write_bytes(text.encode("utf-8"))

# Trados exports UTF-16. Same content as 02-tags.tmx (CJK and emoji: surrogate pairs), CRLF.
utf16 = FILES["02-tags.tmx"].replace('encoding="UTF-8"', 'encoding="UTF-16"').replace("\n", "\r\n")
ENCODED = {
    "05-utf16le-bom.tmx": ("﻿" + utf16).encode("utf-16-le"),
    "06-utf16be-bom.tmx": ("﻿" + utf16).encode("utf-16-be"),
    "07-utf16le-nobom.tmx": utf16.encode("utf-16-le"),
}
for name, data in ENCODED.items():
    (OUT / name).write_bytes(data)
print(f"wrote {len(FILES) + len(ENCODED)} files to {OUT}")
