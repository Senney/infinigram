//! Writes a diagram as the HTML page, from the parts that `build.mjs` made:
//! `cargo run -p infinigram-page --release --example export -- PARTS DIAGRAM.izd OUT.html [START]`
//! `stress`, or `sample`, in place of the file gives the speed test or the sample.

use std::path::Path;

use infinigram_core::model::Diagram;
use infinigram_page::PageParts;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [parts, from, to, rest @ ..] = &args[..] else {
        return Err("usage: export PARTS DIAGRAM.izd OUT.html [START]".into());
    };
    let text = |name: &str| std::fs::read_to_string(Path::new(parts).join(name));
    let (script, style, fonts) = (text("viewer.js")?, text("style.css")?, text("fonts.css")?);
    let (body, licenses) = (text("body.html")?, text("licenses.txt")?);
    let wasm = std::fs::read(Path::new(parts).join("viewer.wasm.gz"))?;
    let diagram = match from.as_str() {
        "stress" => infinigram_core::stress::stress(),
        "sample" => Diagram::from_json(infinigram_core::sample())?,
        file => Diagram::from_json(&std::fs::read_to_string(file)?)?,
    };
    let page = infinigram_page::assemble(
        &PageParts {
            script: &script,
            wasm_gz: &wasm,
            style: &style,
            fonts: &fonts,
            body: &body,
            licenses: &licenses,
        },
        &diagram,
        None,
        rest.first().map(String::as_str),
    );
    std::fs::write(to, page)?;
    Ok(())
}
