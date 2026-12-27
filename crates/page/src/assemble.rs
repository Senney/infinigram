//! Puts a diagram and the page together as one HTML file that needs nothing else.

use flate2::Compression;
use flate2::write::GzEncoder;
use infinigram_core::icons;
use infinigram_core::model::{Diagram, Op};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

/// The page, ready to have a diagram put in it. `build.mjs` writes one file for each field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageParts<'built> {
    /// `viewer.js`.
    pub script: &'built str,
    /// `viewer.wasm.gz`: the WebAssembly, gzipped.
    pub wasm_gz: &'built [u8],
    /// `style.css`.
    pub style: &'built str,
    /// `fonts.css`: the five fonts, inline.
    pub fonts: &'built str,
    /// `body.html`.
    pub body: &'built str,
    /// `licenses.txt`: notices for what every file contains.
    pub licenses: &'built str,
}

/// Why a file made of the parts would not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartsError {
    /// A browser reads the script with other line ends than these, and then its hash is not the one in the rules.
    ScriptLineEnds,
    /// The script holds what closes a `script` element, or opens a comment.
    ScriptEndsElement,
    /// The style or the fonts hold what closes a `style` element.
    StyleEndsElement,
    /// The licenses hold what closes a comment.
    NoticesEndComment,
}

impl fmt::Display for PartsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ScriptLineEnds => "The script has to have plain line ends.",
            Self::ScriptEndsElement => "The script would end its own element.",
            Self::StyleEndsElement => "The style would end its own element.",
            Self::NoticesEndComment => "The notices would end the comment they are in.",
        })
    }
}

impl Error for PartsError {}

impl PageParts<'_> {
    /// Whether no part would end the element it is put in, and the script keeps the hash it is named by. For the build
    /// and its tests.
    ///
    /// # Errors
    /// What is wrong with the first part that would not work.
    pub fn check(&self) -> Result<(), PartsError> {
        if self.script.contains('\r') {
            return Err(PartsError::ScriptLineEnds);
        }
        let script = self.script.to_ascii_lowercase();
        if script.contains("</script") || script.contains("<!--") {
            return Err(PartsError::ScriptEndsElement);
        }
        let styled = |s: &str| s.to_ascii_lowercase().contains("</style");
        if styled(self.style) || styled(self.fonts) {
            return Err(PartsError::StyleEndsElement);
        }
        if self.licenses.contains("-->") || self.licenses.contains("--!>") {
            return Err(PartsError::NoticesEndComment);
        }
        Ok(())
    }
}

fn escape(s: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' | '<' | '>' | '"' => {
                let _ = write!(out, "&#{};", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out
}

fn base64(out: &mut String, data: &[u8]) {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    out.reserve(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let v = chunk
            .iter()
            .enumerate()
            .fold(0u32, |v, (i, &b)| v | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(DIGITS[(v >> (18 - 6 * i)) as usize & 63])
            } else {
                '='
            });
        }
    }
}

fn gzip(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;

    let mut to = GzEncoder::new(Vec::new(), Compression::new(9));
    // Writing into memory cannot fail.
    let _ = to.write_all(data);
    to.finish().unwrap_or_default()
}

/// The diagram with only the pictures that it shows, and the icons that it uses. Pictures nobody placed stay private.
fn contents(diagram: &Diagram) -> (String, String) {
    use std::fmt::Write as _;

    let mut names = BTreeSet::new();
    let mut shown = BTreeSet::new();
    for node in diagram.walk(diagram.root()) {
        if let Some(icon) = &diagram[node].icon {
            names.insert(icon.as_str());
        }
        if let Some(img) = &diagram[node].image {
            shown.insert(img.as_str());
        }
    }
    let spare: Vec<String> = diagram
        .assets()
        .iter()
        .filter(|(id, _)| !shown.contains(id))
        .map(|(id, _)| id.to_owned())
        .collect();
    let json = if spare.is_empty() {
        diagram.to_json()
    } else {
        let mut copy = diagram.clone();
        let ops = spare.into_iter().map(|id| Op::asset(id, None)).collect();
        // Taking a picture away cannot fail. Were it to, nothing of the diagram goes out rather than all of it.
        match copy.apply(ops) {
            Ok(_) => copy.to_json(),
            Err(_) => Diagram::blank().to_json(),
        }
    };
    let mut list = String::new();
    let used = names.iter().filter_map(|name| icons::get(name));
    for icon in used {
        let _ = writeln!(list, "{}\t{}", icon.name, icon.path);
    }
    (json, list)
}

/// The whole diagram as one page that anyone can open and explore, but not change. The title is the diagram's name
/// unless another is given. `start` is the file id of a box to open on, instead of the whole diagram.
pub fn assemble(
    parts: &PageParts<'_>,
    diagram: &Diagram,
    title: Option<&str>,
    start: Option<&str>,
) -> String {
    let mut hash = String::new();
    base64(&mut hash, &Sha256::digest(parts.script.as_bytes()));
    // The browser itself then refuses anything from the network, and any script but this one. 'wasm-unsafe-eval' lets
    // that script start its WebAssembly, and nothing else.
    let rules = format!(
        "default-src 'none'; script-src 'sha256-{hash}' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; img-src data:; \
         font-src data:; base-uri 'none'; form-action 'none'"
    );
    let name = &diagram[diagram.root()].name;
    let title = title.unwrap_or(if name.is_empty() { "Diagram" } else { name });
    let (json, list) = contents(diagram);
    // Base64 has no <, so no text in the diagram can end the element that holds it.
    let mut wasm = String::new();
    base64(&mut wasm, parts.wasm_gz);
    let (mut data, mut icons) = (String::new(), String::new());
    base64(&mut data, &gzip(json.as_bytes()));
    base64(&mut icons, &gzip(list.as_bytes()));
    let start = start.map_or(String::new(), |s| format!(" data-start=\"{}\"", escape(s)));
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="{rules}">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="generator" content="Infinigram">
<title>{title}</title>
<!--
{licenses}
-->
<style>{fonts}{style}</style>
</head>
<body>
{body}
<script type="application/octet-stream" id="wasm">{wasm}</script>
<script type="application/octet-stream" id="icons">{icons}</script>
<script type="application/octet-stream" id="diagram"{start}>{data}</script>
<script>{script}</script>
</body>
</html>
"#,
        title = escape(title),
        licenses = parts.licenses,
        fonts = parts.fonts,
        style = parts.style,
        body = parts.body,
        script = parts.script,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads() {
        for (from, to) in [("a", "YQ=="), ("ab", "YWI="), ("abc", "YWJj")] {
            let mut s = String::new();
            base64(&mut s, from.as_bytes());
            assert_eq!(s, to);
        }
    }
}
