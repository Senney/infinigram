//! What exported files are called.

use infinigram_core::model::Diagram;
use infinigram_core::place;

/// The file name offered for an export or a new save: the diagram's name with this ending.
pub fn suggested_name(diagram: &Diagram, ending: &str) -> String {
    format!(
        "{}.{ending}",
        place::file_name(&diagram[diagram.root()].name)
    )
}

/// What the save window calls a file of this ending.
#[must_use]
pub fn kind_name(ending: &str) -> String {
    match ending {
        "html" => "Web page".into(),
        "izd" => "Infinigram diagram".into(),
        _ => format!("{} picture", ending.to_uppercase()),
    }
}
