//! What exported files are called.

use infinigram_core::model::Diagram;
use infinigram_core::place::file_name;

/// The file name offered for an export or a new save: the diagram's name with this ending.
pub fn suggested_name(d: &Diagram, ending: &str) -> String {
    format!("{}.{ending}", file_name(&d[d.root()].name))
}

/// What the save window calls a file of this ending.
pub fn kind_name(ending: &str) -> String {
    match ending {
        "html" => "Web page".into(),
        "izd" => "Infinigram diagram".into(),
        _ => format!("{} picture", ending.to_uppercase()),
    }
}
