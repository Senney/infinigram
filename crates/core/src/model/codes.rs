//! The numbers that stand for the known fields of boxes, arrows and pictures, as [`super::order::Order`] keeps them.

/// The known fields of one kind of record.
pub(crate) trait FieldCode: Copy + PartialEq + 'static {
    /// All of them, in the order of their numbers, which run from 1.
    const ALL: &[Self];

    /// The field with this name in files.
    fn of(key: &str) -> Option<Self>;

    /// Its name in files.
    fn name(self) -> &'static str;

    /// Its number, from 1 to 30.
    fn number(self) -> u8;

    fn from_number(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number).wrapping_sub(1)).copied()
    }
}

/// Writes an enum of fields with their numbers and names, so that each is listed once. The numbers have to run from
/// 1 without gaps.
macro_rules! codes {
    ($type:ident: $($variant:ident = $number:literal $text:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $type {
            $($variant = $number,)+
        }

        impl FieldCode for $type {
            const ALL: &[Self] = &[$(Self::$variant),+];

            fn of(key: &str) -> Option<Self> {
                match key {
                    $($text => Some(Self::$variant),)+
                    _ => None,
                }
            }

            fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            fn number(self) -> u8 {
                self as u8
            }
        }
    };
}

codes!(BoxCode: Id = 1 "id", Kind = 2 "kind", Name = 3 "name", Description = 4 "desc", Code = 5 "code", X = 6 "x",
    Y = 7 "y", W = 8 "w", H = 9 "h", Kids = 10 "kids", Shape = 11 "shape", Icon = 12 "icon", Image = 13 "img",
    Color = 14 "color", FontSize = 15 "fs", StrokeWidth = 16 "sw", Points = 17 "pts");
codes!(EdgeCode: Id = 1 "id", From = 2 "from", To = 3 "to", Label = 4 "label", Dash = 5 "dash", Color = 6 "color",
    Tail = 7 "tail", Head = 8 "head", Via = 9 "via", Heads = 10 "heads");
codes!(AssetCode: Name = 1 "name", Src = 2 "src", Ratio = 3 "ratio");
