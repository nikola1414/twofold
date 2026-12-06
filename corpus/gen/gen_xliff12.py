"""Generate the synthetic XLIFF 1.2 corpus. Run: python corpus/gen/gen_xliff12.py
Writes exact bytes (BOM, CRLF) so every file is reproducible."""
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "synthetic" / "xliff12"


def doc(units, src="en-US", tgt="sr-RS", nl="\n"):
    head = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">\n'
        f' <file original="doc.txt" source-language="{src}" target-language="{tgt}" datatype="plaintext">\n'
        "  <body>\n"
    )
    tail = "  </body>\n </file>\n</xliff>\n"
    return (head + "".join(units) + tail).replace("\n", nl)


def tu(i, source, target=None, attrs="", extra=""):
    t = "" if target is None else f"    <target{target[1]}>{target[0]}</target>\n"
    return f'   <trans-unit id="{i}"{attrs}>\n    <source>{source}</source>\n{t}{extra}   </trans-unit>\n'


T = lambda text, attrs=' state="translated"': (text, attrs)  # noqa: E731

FILES = {
    "01-basic.xlf": doc([
        tu(1, "Hello world.", T("Zdravo svete.")),
        tu(2, "Press the button.", T("Pritisnite dugme.", ' state="needs-translation"')),
    ]),
    "02-nested-tags.xlf": doc([
        tu(1, 'Click <g id="1">the <g id="2">red</g> button</g> now.',
           T('Kliknite <g id="1">na <g id="2">crveno</g> dugme</g> sada.')),
        tu(2, 'Line<x id="3"/>break and <bpt id="4">&lt;b&gt;</bpt>bold<ept id="4">&lt;/b&gt;</ept>.',
           T('Prelom<x id="3"/>reda i <bpt id="4">&lt;b&gt;</bpt>podebljano<ept id="4">&lt;/b&gt;</ept>.')),
        tu(3, 'Text with <ph id="5">{0}</ph> and <it id="6" pos="open">&lt;i&gt;</it>italic.', None),
    ]),
    "03-empty-targets.xlf": doc([
        tu(1, "Empty target.", T("", ' state="new"')),
        tu(2, "Self-closing target.", None, extra="    <target/>\n"),
    ]),
    "04-missing-targets.xlf": doc([tu(1, "No target at all."), tu(2, "Also none.")]),
    "05-locked.xlf": doc([
        tu(1, "Do not translate.", T("Do not translate."), attrs=' translate="no"'),
        tu(2, "Locked segment.", T("Zakljucan segment.", ' state="final"'), attrs=' sdl:locked="true" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0"'),
        tu(3, "Normal segment.", None),
    ]),
    "06-notes.xlf": doc([
        tu(1, "Save", T("Sacuvaj"), extra='    <note from="dev">Button label, max 10 chars.</note>\n    <note>Second note &amp; entity.</note>\n'),
        tu(2, "Cancel", None, attrs=' maxwidth="10" size-unit="char"', extra="    <note>Keep short.</note>\n"),
    ]),
    "07-cjk.xlf": doc([
        tu(1, "Open the file.", T("ファイルを開きます。")),
        tu(2, "Save changes?", T("保存更改吗？")),
        tu(3, "Settings", T("설정")),
    ], tgt="ja-JP"),
    "08-rtl.xlf": doc([
        tu(1, "Welcome to version 2.0.", T("مرحبا بكم في الإصدار 2.0.")),
        tu(2, 'Mixed <g id="1">bidi</g> text.', T('טקסט <g id="1">bidi</g> מעורב.')),
    ], tgt="ar-SA"),
    "09-emoji.xlf": doc([
        tu(1, "Great job \U0001F44D", T("Odlican posao \U0001F44D")),
        tu(2, "Family: \U0001F468‍\U0001F469‍\U0001F467 flag: \U0001F1F7\U0001F1F8", None),
    ]),
    "10-crlf.xlf": doc([tu(1, "Windows line endings.", T("Windows prelomi redova.")), tu(2, "Second.")], nl="\r\n"),
    "11-bom.xlf": "﻿" + doc([tu(1, "File starts with a BOM.", T("Fajl pocinje sa BOM."))]),
    "12-large.xlf": doc([
        tu(i, f'Segment {i} with <g id="{i}">tag</g> and number {i * 1000}.5.',
           T(f'Segment {i} sa <g id="{i}">tagom</g> i brojem {i * 1000},5.') if i % 3 else None)
        for i in range(1, 2501)
    ]),
    "13-entities-cdata.xlf": doc([
        tu(1, "A &amp; B &lt; C &#169; &#x263A;", T("A &amp; B &lt; C &#169; &#x263A;")),
        tu(2, "<![CDATA[Raw <b>markup</b>]]>", None),
        "   <!-- comment between units -->\n",
    ]),
}

for name, text in FILES.items():
    (OUT / name).write_bytes(text.encode("utf-8"))
print(f"wrote {len(FILES)} files to {OUT}")
