use twofold_xliff::Xliff12;

#[test]
fn maxwidth_in_chars_only() {
    let xml = br#"<?xml version="1.0"?>
<xliff version="1.2"><file source-language="en" target-language="de" datatype="plaintext" original="x"><body>
<trans-unit id="a" maxwidth="10" size-unit="char"><source>Hi</source></trans-unit>
<trans-unit id="b" maxwidth="10"><source>Hi</source></trans-unit>
<trans-unit id="c"><source>Hi</source></trans-unit>
</body></file></xliff>"#;
    let doc = Xliff12::parse(xml.to_vec()).unwrap();
    let max: Vec<_> = doc.segments.iter().map(|s| s.max_len).collect();
    assert_eq!(
        max,
        [Some(10), None, None],
        "pixel (the default unit) is not checked"
    );
}
