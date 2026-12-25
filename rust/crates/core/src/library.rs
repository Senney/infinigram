//! The built-in shapes and colours. Vendor-neutral on purpose.

use crate::model::{Color, Kind, Shape};

/// Every kind with the name people see, in the order they are listed.
pub const KINDS: [(Kind, &str); 19] = [
    (Kind::System, "System"),
    (Kind::App, "App"),
    (Kind::Service, "Service"),
    (Kind::Component, "Component"),
    (Kind::Class, "Class"),
    (Kind::Field, "Field"),
    (Kind::Method, "Method"),
    (Kind::Step, "Step"),
    (Kind::State, "State"),
    (Kind::Database, "Database"),
    (Kind::Table, "Table"),
    (Kind::Column, "Column"),
    (Kind::Queue, "Queue"),
    (Kind::External, "External system"),
    (Kind::Actor, "Person"),
    (Kind::Group, "Boundary"),
    (Kind::Note, "Sticky note"),
    (Kind::Text, "Text"),
    (Kind::Ink, "Drawing"),
];

/// The name people see for a kind. "Box" for one this version does not know.
pub fn kind_name(kind: Kind) -> &'static str {
    KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("Box", |(_, name)| name)
}

/// What a box drawn inside each kind starts out as.
pub fn next_kind(kind: Kind) -> Option<Kind> {
    use Kind::*;
    Some(match kind {
        System | Group => Service,
        App | Service => Component,
        Component => Class,
        Class => Method,
        Method | Step => Step,
        Database => Table,
        Table => Column,
        Column | State => State,
        _ => return None,
    })
}

/// Drawn as one line: name on the left, type on the right.
pub fn is_row(kind: Kind) -> bool {
    matches!(kind, Kind::Field | Kind::Method | Kind::Column)
}

/// These hold nothing, so they never open.
pub fn is_leaf(kind: Kind) -> bool {
    matches!(kind, Kind::Note | Kind::Text | Kind::Ink)
}

/// The word for `n` of something.
pub fn plural(word: &str, n: usize) -> String {
    if n == 1 {
        word.to_owned()
    } else if ["ss", "x", "ch"].iter().any(|end| word.ends_with(end)) {
        format!("{word}es")
    } else if word.ends_with("person") {
        "people".to_owned()
    } else if word.ends_with("ary") {
        format!("{}ies", &word[..word.len() - 1])
    } else {
        format!("{word}s")
    }
}

/// Something that can be placed on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryItem {
    /// What the new box is called.
    pub name: String,
    /// What it becomes.
    pub kind: Kind,
    /// Name of a built-in icon.
    pub icon: Option<String>,
    /// Id of an imported picture.
    pub img: Option<String>,
    /// The picture's data URL, to show it in a list.
    pub src: Option<String>,
    /// Outline.
    pub shape: Option<Shape>,
    /// Colour.
    pub color: Option<Color>,
    /// Height over width.
    pub ratio: Option<f64>,
    /// Shown with an icon in the list, but placed without one.
    pub plain: bool,
}

/// One built-in shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// What it is called.
    pub label: &'static str,
    /// Its icon in the list.
    pub icon: &'static str,
    /// What it becomes.
    pub kind: Kind,
    /// Outline.
    pub shape: Option<Shape>,
    /// Colour.
    pub color: Option<Color>,
    /// Height over width.
    pub ratio: Option<f64>,
}

const fn row(label: &'static str, icon: &'static str, kind: Kind) -> Row {
    Row {
        label,
        icon,
        kind,
        shape: None,
        color: None,
        ratio: None,
    }
}

impl Row {
    /// This shape as something to place. `heading` is the group it is listed under.
    pub fn item(&self, heading: &str) -> LibraryItem {
        LibraryItem {
            name: self.label.into(),
            kind: self.kind,
            icon: Some(self.icon.into()),
            img: None,
            src: None,
            shape: self.shape,
            color: self.color,
            ratio: self.ratio,
            plain: heading == "Basics" || heading == "Code and logic",
        }
    }

    const fn shape(mut self, shape: Shape) -> Row {
        self.shape = Some(shape);
        self
    }
    const fn color(mut self, color: Color) -> Row {
        self.color = Some(color);
        self
    }
    const fn ratio(mut self, ratio: f64) -> Row {
        self.ratio = Some(ratio);
        self
    }
}

/// The built-in shapes, by heading. The first group is placed without icons.
pub const LIBRARY: &[(&str, &[Row])] = {
    use Kind::*;
    use Shape::{Cylinder, Ellipse, Hexagon, Pill, Slant};
    const DIAMOND: Shape = Shape::Diamond;
    const ICON: Shape = Shape::Icon;
    &[
        (
            "Basics",
            &[
                row("Box", "square", Component),
                row("Rounded", "circle-dot", State).shape(Pill),
                row("Circle", "circle", Component).shape(Ellipse).ratio(1.0),
                row("Diamond", "diamond", Step).shape(DIAMOND).ratio(0.8),
                row("Hexagon", "hexagon", Component).shape(Hexagon),
                row("Slanted", "code", Step).shape(Slant),
                row("Boundary", "square-dashed", Group).ratio(0.7),
                row("Sticky note", "sticky-note", Note).ratio(0.9),
            ],
        ),
        (
            "People and apps",
            &[
                row("User", "user", Actor).shape(ICON).ratio(1.0),
                row("Team", "users", Actor).shape(ICON).ratio(1.0),
                row("Browser", "app-window", App),
                row("Mobile app", "smartphone", App),
                row("Desktop app", "monitor", App),
                row("Terminal", "terminal", App),
                row("Device", "cpu", App),
            ],
        ),
        (
            "Compute",
            &[
                row("Service", "server", Service),
                row("Container", "container", Service),
                row("Function", "zap", Component),
                row("Worker", "cog", Component),
                row("Scheduled job", "clock", Component),
                row("Workflow", "workflow", Component),
                row("Virtual machine", "box", Service),
                row("AI model", "brain", Service),
            ],
        ),
        (
            "Data",
            &[
                row("Database", "database", Database).shape(Cylinder),
                row("Cache", "memory-stick", Database)
                    .shape(Cylinder)
                    .color(Color::Red),
                row("Object storage", "archive", Component),
                row("File store", "folder", Component),
                row("Search index", "search", Component),
                row("Warehouse", "warehouse", Database).shape(Cylinder),
                row("Table", "table-2", Table),
                row("Column", "columns-3", Column).ratio(0.12),
            ],
        ),
        (
            "Messaging",
            &[
                row("Queue", "list-ordered", Queue).shape(Slant),
                row("Topic", "radio", Queue).shape(Slant),
                row("Stream", "waypoints", Queue).shape(Slant),
                row("Webhook", "webhook", Component),
                row("Email", "mail", Component),
                row("Notification", "bell", Component),
            ],
        ),
        (
            "Network",
            &[
                row("API gateway", "door-open", Service),
                row("Load balancer", "split", Service),
                row("CDN", "globe", Service),
                row("DNS", "route", Service),
                row("Firewall", "brick-wall-shield", Service),
                row("Internet", "cloud", External).shape(ICON).ratio(0.8),
                row("Network", "network", Group).ratio(0.7),
                row("External", "plug", External),
            ],
        ),
        (
            "Security and operations",
            &[
                row("Identity", "id-card", Service),
                row("Secrets", "key-round", Service),
                row("Monitoring", "activity", Service),
                row("Logs", "scroll-text", Service),
                row("Dashboard", "chart-line", App),
            ],
        ),
        (
            "Code and logic",
            &[
                row("Component", "component", Component),
                row("Class", "braces", Class).ratio(1.0),
                row("Method", "code", Method).ratio(0.22),
                row("Field", "circle-dot", Field).ratio(0.08),
                row("Step", "play", Step),
                row("Decision", "git-fork", Step).shape(DIAMOND).ratio(0.8),
                row("Start", "circle-play", State)
                    .shape(Pill)
                    .color(Color::Green)
                    .ratio(0.45),
                row("End", "circle-stop", State)
                    .shape(Pill)
                    .color(Color::Red)
                    .ratio(0.45),
            ],
        ),
    ]
};

/// Colours a person can pick, as `0xRRGGBB`: fill in the light theme, fill in the dark theme,
/// line in the light theme, line in the dark theme.
pub const COLORS: [(Color, [u32; 4]); 7] = [
    (Color::Yellow, [0xffe08a, 0x5c4710, 0x94680a, 0xf0c04a]),
    (Color::Red, [0xffd0c4, 0x5e2618, 0xc8371e, 0xff7a5e]),
    (Color::Plum, [0xead3ee, 0x4d2a55, 0x8a3a9c, 0xdc9bea]),
    (Color::Blue, [0xcfe0fb, 0x1f3a66, 0x2257c4, 0x8db4ff]),
    (Color::Teal, [0xbfe0e2, 0x164a50, 0x0f6b76, 0x67c5cf]),
    (Color::Green, [0xcfe8c4, 0x2a4a22, 0x2f7a1f, 0x8bd177]),
    (Color::Dark, [0x2b2825, 0x0b0a09, 0x171513, 0xf1eeea]),
];

/// The four shades of a colour, in the order `COLORS` gives them. `None` for one this version does not know.
pub fn shades(color: Color) -> Option<[u32; 4]> {
    COLORS
        .iter()
        .find(|(c, _)| *c == color)
        .map(|(_, shades)| *shades)
}
