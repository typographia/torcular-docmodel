use serde::{Deserialize, Serialize};

use crate::attrs::Attrs;
use crate::geometry::{Affine, Point, Pt, Quad, Rect};

pub type RegionId = u32;
pub type FontId = u32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FontFace {
    pub name: String,
    pub family: Option<String>,
    pub weight: u16,
    pub italic: bool,
    pub embedded: bool,
}

impl Default for FontFace {
    fn default() -> Self {
        Self {
            name: String::new(),
            family: None,
            weight: 400,
            italic: false,
            embedded: false,
        }
    }
}

/// Where a page fact came from.  Provider-specific ids stay here; the rest of
/// the model consumes stable fields.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceRef {
    pub provider: String,
    pub page: u32,
    pub object: Option<u32>,
    pub stream: Option<u32>,
    pub byte_range: Option<(u64, u64)>,
    pub mcid: Option<u32>,
    pub block: Option<String>,
    pub glyph: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CharStyle {
    pub weight: u16,
    pub italic: bool,
    pub colour: [u8; 4],
    pub rise: Pt,
    pub letter_spacing: Pt,
    pub underline: bool,
    pub strikeout: bool,
}

impl Default for CharStyle {
    fn default() -> Self {
        Self {
            weight: 400,
            italic: false,
            colour: [0, 0, 0, 255],
            rise: 0.0,
            letter_spacing: 0.0,
            underline: false,
            strikeout: false,
        }
    }
}

/// Duplicate-paint multiplicity for faux bold/shadow/overprint.  The text
/// model sees one character; the paint layer replays copies at offsets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintCopies {
    pub copies: u8,
    pub offsets: Vec<Point>,
}

impl Default for PaintCopies {
    fn default() -> Self {
        Self {
            copies: 1,
            offsets: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WritingMode {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Justify {
    #[default]
    Unknown,
    Left,
    Center,
    Right,
    Full,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleSpan {
    pub start: u32,
    pub end: u32,
    pub style: CharStyle,
    pub font: FontId,
    pub size: Pt,
    /// Stable tag id used by the translation protocol; 0 means anonymous.
    pub tag: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Char {
    pub unicode: Option<char>,
    pub code: u32,
    pub font: FontId,
    pub size: Pt,
    pub origin: Point,
    pub advance: Point,
    pub quad: Quad,
    pub trf: Affine,
    pub style: CharStyle,
    pub paint: PaintCopies,
    pub bidi_level: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextLine {
    pub bbox: Rect,
    pub origin: Point,
    /// Normalized baseline direction in page space.
    pub dir: Point,
    pub chars: Vec<Char>,
    pub justify: Justify,
}

impl Default for TextLine {
    fn default() -> Self {
        Self {
            bbox: Rect::ZERO,
            origin: Point::ZERO,
            dir: Point::new(1.0, 0.0),
            chars: Vec::new(),
            justify: Justify::Unknown,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TextContent {
    pub lines: Vec<TextLine>,
    /// Region-dominant style.
    pub style: CharStyle,
    pub spans: Vec<StyleSpan>,
    pub writing_mode: WritingMode,
    pub align: TextAlign,
    pub leading: Pt,
    pub first_line_indent: Pt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsKind {
    #[default]
    Drawing,
    Separator,
    Rule,
    Background,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GraphicsRef {
    pub kind: GraphicsKind,
    pub source: SourceRef,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageRef {
    pub asset: u32,
    pub source: SourceRef,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionKind {
    Document,
    Section,
    Paragraph,
    Text,
    Heading,
    Title,
    Caption,
    Footnote,
    Reference,
    List,
    ListItem,
    Table,
    TableRow,
    TableCell,
    Figure,
    Form,
    KeyValueArea,
    Abstract,
    Quote,
    Formula,
    Code,
    Header,
    Footer,
    PageNumber,
    MarginNote,
    Watermark,
    Image,
    Chart,
    Drawing,
    Separator,
    Background,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: RegionId,
    pub parent: Option<RegionId>,
    pub kind: RegionKind,
    pub bbox: Rect,
    pub quad: Quad,
    /// Region-local (x right, y down) to page-space (y up).
    pub frame: Affine,
    pub reading_order: u32,
    pub z_order: u32,
    pub children: Vec<RegionId>,
    pub text: Option<TextContent>,
    pub graphics: Option<GraphicsRef>,
    pub image: Option<ImageRef>,
    pub source: SourceRef,
    pub confidence: f32,
    /// Original provider/model label, preserved for diagnostics.
    pub raw_label: Option<String>,
    /// Structured extension attributes (ids, classes, key-values).
    pub attrs: Option<Attrs>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VisualPage {
    pub index: u32,
    pub box_page: Rect,
    pub regions: Vec<Region>,
    pub reading_order: Vec<RegionId>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VisualDoc {
    pub fonts: Vec<FontFace>,
    pub pages: Vec<VisualPage>,
}
