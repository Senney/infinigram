//! Replays `recordings/convert.json`, checks what SVG import takes out, and feeds both odd input.

mod compare_json;

use compare_json::Rng;
use infinigram_core::convert;
use serde_json::{Map, Value, json};
use std::str;

#[test]
fn recorded_libraries() {
    let (_, cases) = compare_json::recording("convert.json");
    let mut wrong = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().expect("a string");
        let got = convert::excalidraw_icons(c["text"].as_str().expect("a string")).map(|list| {
            list.iter()
                .map(|a| json!({"name": a.name, "src": &*a.src, "ratio": a.ratio}))
                .collect::<Vec<_>>()
        });
        let same = match (&got, c.get("error")) {
            (Ok(list), None) => compare_json::differ(&json!(list), &c["assets"], "assets"),
            // The text is not JSON, and the words were the JSON reader's own.
            (Err(_), Some(Value::Null)) => None,
            (Err(e), Some(want)) => compare_json::differ(&json!(e), want, "error"),
            _ => Some(format!("{got:?} instead of {:?}", c.get("error"))),
        };
        if let Some(d) = same {
            wrong.push(format!("{name}: {d}"));
        }
    }
    compare_json::report(cases.len(), wrong);
}

/// The SVG text in the data URL.
fn cleaned(svg: &str) -> String {
    let src = convert::clean_svg(svg).expect("the SVG is accepted").src;
    let coded = src
        .strip_prefix("data:image/svg+xml;charset=utf-8,")
        .expect("a data URL of an SVG");
    let mut bytes = Vec::new();
    let mut rest = coded.as_bytes();
    while let Some((&b, after)) = rest.split_first() {
        if b == b'%' {
            let hex = str::from_utf8(&after[..2]).expect("the text is UTF-8");
            bytes.push(u8::from_str_radix(hex, 16).expect("two hex digits"));
            rest = &after[2..];
        } else {
            bytes.push(b);
            rest = after;
        }
    }
    String::from_utf8(bytes).expect("the text is UTF-8")
}

#[test]
fn svg_size() {
    let svg =
        convert::clean_svg(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50"/>"#)
            .expect("the SVG is accepted");
    assert_eq!(svg.ratio, 0.5);
    let out =
        cleaned(r#"<svg xmlns="http://www.w3.org/2000/svg" width="20px" height="40"><g/></svg>"#);
    assert_eq!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="256" viewBox="0 0 20 40"><g/></svg>"#
    );
    for bad in [
        "",
        "<svg>",
        "<html/>",
        "<a:svg xmlns:a=\"http://www.w3.org/2000/svg\"/>",
        "nothing",
    ] {
        assert_eq!(
            convert::clean_svg(bad),
            Err("That SVG could not be read.".into()),
            "{bad}"
        );
    }
}

#[test]
fn svg_keeps_drawing_and_loses_the_rest() {
    let out = cleaned(
        r##"<?xml version="1.0"?><?xml-stylesheet href="http://bad/a.css"?>
<!DOCTYPE svg [<!ENTITY ns "http://www.w3.org/2000/svg">]>
<svg xmlns="&ns;" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:h="http://www.w3.org/1999/xhtml"
     viewBox="0 0 10 10" onload="bad()" style="background:url(http://bad/x)">
  <!-- bad -->
  <script>bad()</script><h:iframe src="http://bad"/><foreignObject><h:p>bad</h:p></foreignObject>
  <defs><linearGradient id="g"/></defs>
  <style>rect { fill: url(#g) }</style>
  <style>@import "http://bad/b.css";</style>
  <style><![CDATA[rect { fill: u\72l(http://bad) }]]></style>
  <rect fill="url(#g)" onclick="bad()" width="5" height="5"/>
  <rect fill="url( 'http://bad/c' )" mask="URL(//bad)" style="fill:u\rl(http://bad)" width="1" height="1"/>
  <a href="javascript:bad()"><text x="1">a &lt; b</text></a>
  <image xlink:href="http://bad/d.png"/><image href="data:image/png;base64,AA=="/>
  <image href="data:image/svg+xml,bad"/><use xlink:href="#g"/><use href="other.svg#g"/>
  <set attributeName="onload" to="bad()"/><animate attributeName="xlink:href" values="http://bad"/>
  <animate attributeName="x" from="0" to="1"/>
</svg>"##,
    );
    assert!(!out.contains("bad"), "{out}");
    for kept in [
        "linearGradient",
        "fill: url(#g)",
        "fill=\"url(#g)\"",
        "a &lt; b",
        "data:image/png;base64,AA==",
        "xlink:href=\"#g\"",
        "attributeName=\"x\"",
        "width=\"256\"",
    ] {
        assert!(out.contains(kept), "{kept} is missing: {out}");
    }
    // What comes out is itself readable, and stays as it is.
    assert_eq!(cleaned(&out), out);
}

#[test]
fn svg_that_would_fill_memory_or_the_stack() {
    let long = "a".repeat(1000);
    let entity = format!(r#"<!DOCTYPE svg [<!ENTITY a "{long}">]><svg>&a;&a;</svg>"#);
    assert!(convert::clean_svg(&entity).is_err());
    let laughs = r#"<!DOCTYPE svg [<!ENTITY a "&a;&a;">]><svg>&a;</svg>"#;
    assert!(convert::clean_svg(laughs).is_err());
    let deep = format!(
        "<svg>{}{}</svg>",
        "<g>".repeat(100_000),
        "</g>".repeat(100_000)
    );
    assert!(convert::clean_svg(&deep).is_ok());
}

#[test]
fn odd_svg_does_not_panic() {
    const PIECES: &[&str] = &[
        "<svg",
        "</svg>",
        "<g",
        "</g>",
        "<style>",
        "</style>",
        "<!DOCTYPE svg [",
        "<!ENTITY a ",
        "]>",
        "&a;",
        "&#60;",
        " ",
        " viewBox=",
        " width=",
        " href=",
        " xmlns=",
        " xmlns:xlink=",
        " xlink:href=",
        "\"",
        "'",
        "=",
        ">",
        "/>",
        "<",
        "&",
        "-5",
        "1e999",
        "0",
        ".",
        "px",
        ",",
        "url(",
        ")",
        "data:image/",
        "png",
        "#",
        "é",
        "😀",
        "<![CDATA[",
        "]]>",
        "<!--",
        "-->",
        "<?xml ",
        "?>",
    ];
    let mut r = Rng(11);
    for _ in 0..30000 {
        let middle = r.text(PIECES, 30);
        let _ = convert::clean_svg(&middle);
        let _ = convert::clean_svg(&format!("<svg {middle}>{middle}</svg>"));
        let _ = convert::clean_svg(&format!("<svg viewBox=\"{middle}\" width=\"{middle}\"/>"));
    }
}

#[test]
fn odd_libraries_do_not_panic() {
    const PIECES: &[&str] = &[
        "{",
        "}",
        "[",
        "]",
        ",",
        ":",
        "\"libraryItems\"",
        "\"library\"",
        "\"elements\"",
        "\"name\"",
        "\"type\"",
        "\"text\"",
        "\"arrow\"",
        "\"points\"",
        "\"x\"",
        "\"width\"",
        "null",
        "true",
        "1",
        "1e400",
        "-0",
        "\"\"",
        "\"\\ud800\"",
        "\"a\\nb\"",
    ];
    let mut r = Rng(13);
    let value = |r: &mut Rng| -> Value {
        match r.below(8) {
            0 => Value::Null,
            1 => json!(1e308),
            2 => json!(-(r.below(100) as f64) / 8.0),
            3 => json!("a\n<b>"),
            4 => json!([[1, 2], [3, 4], [1, 2]]),
            5 => json!([r.below(3), "x"]),
            6 => json!(true),
            _ => json!({}),
        }
    };
    const KEYS: &[&str] = &[
        "x",
        "y",
        "width",
        "height",
        "points",
        "strokeColor",
        "backgroundColor",
        "strokeWidth",
        "strokeStyle",
        "opacity",
        "roundness",
        "text",
        "fontSize",
        "textAlign",
        "angle",
        "isDeleted",
        "name",
    ];
    const TYPES: &[&str] = &[
        "rectangle",
        "ellipse",
        "diamond",
        "line",
        "arrow",
        "text",
        "x",
    ];
    for _ in 0..20000 {
        let _ = convert::excalidraw_icons(&r.text(PIECES, 30));
        let mut e = Map::new();
        e.insert("type".into(), json!(TYPES[r.below(TYPES.len())]));
        for _ in 0..r.below(8) {
            let key = KEYS[r.below(KEYS.len())];
            e.insert(key.into(), value(&mut r));
        }
        let _ =
            convert::excalidraw_icons(&json!({"libraryItems": [{"elements": [e]}]}).to_string());
    }
}
