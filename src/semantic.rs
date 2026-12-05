//! Derived semantic document: a Pandoc-shaped view over VisualDoc.
//!
//! The visual facts stay authoritative.  This module adds stable NodeId values,
//! attributes, a document metadata map, and an out-of-band SpanTable that maps
//! a semantic node back to its region, source ref and character range.  It is
//! deliberately derived: core reader crates do not depend on it, and the
//! translation layer can rebuild it without changing reader output.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geometry::Pt;
use crate::visual::{Region, RegionId, RegionKind, SourceRef, TextContent, VisualDoc};

/// A stable semantic-node id.  It survives line breaking and serialization.
pub type NodeId = u32;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Attrs {
    pub id: String,
    pub classes: Vec<String>,
    pub key_values: Vec<(String, String)>,
}

impl Attrs {
    #[must_use]
    pub fn new(id: impl Into<String>, classes: Vec<String>) -> Self {
        Self {
            id: id.into(),
            classes,
            key_values: Vec::new(),
        }
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.key_values.push((key.into(), value.into()));
    }

    #[must_use]
    pub fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|item| item == class)
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.key_values
            .iter()
            .find(|(item, _)| item == key)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DocMeta {
    pub values: BTreeMap<String, MetaValue>,
}

impl DocMeta {
    pub fn insert(&mut self, key: impl Into<String>, value: MetaValue) {
        self.values.insert(key.into(), value);
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&MetaValue> {
        self.values.get(key)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MetaValue {
    String(String),
    Bool(bool),
    List(Vec<MetaValue>),
    Map(BTreeMap<String, MetaValue>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    #[default]
    Plain,
    Para,
    LineBlock,
    CodeBlock,
    RawPdf,
    Opaque,
    BlockQuote,
    OrderedList,
    BulletList,
    DefinitionList,
    Header,
    HorizontalRule,
    Table,
    Figure,
    Div,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InlineKind {
    #[default]
    Str,
    Emph,
    Underline,
    Strong,
    Strikeout,
    Superscript,
    Subscript,
    SmallCaps,
    Quoted,
    Cite,
    Code,
    Space,
    SoftBreak,
    LineBreak,
    Math,
    RawPdf,
    Link,
    Image,
    Note,
    Span,
    Opaque,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteType {
    Single,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MathType {
    Inline,
    Display,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CitationMode {
    AuthorInText,
    SuppressAuthor,
    Normal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    Left,
    Right,
    Center,
    #[default]
    Default,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListNumberStyle {
    #[default]
    Default,
    Example,
    Decimal,
    LowerRoman,
    UpperRoman,
    LowerAlpha,
    UpperAlpha,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListNumberDelim {
    #[default]
    Default,
    Period,
    OneParen,
    TwoParens,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListAttributes {
    pub start: i64,
    pub style: ListNumberStyle,
    pub delim: ListNumberDelim,
}

impl Default for ListAttributes {
    fn default() -> Self {
        Self {
            start: 1,
            style: ListNumberStyle::Default,
            delim: ListNumberDelim::Default,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharRange {
    pub start: u32,
    pub end: u32,
}

impl CharRange {
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub url: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Citation {
    pub id: String,
    pub prefix: Vec<Inline>,
    pub suffix: Vec<Inline>,
    pub mode: CitationMode,
    pub note_num: i64,
    pub hash: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Inline {
    pub id: NodeId,
    pub kind: InlineKind,
    pub attrs: Attrs,
    pub text: Option<String>,
    pub inlines: Vec<Inline>,
    pub blocks: Vec<Block>,
    pub target: Option<Target>,
    pub region: Option<RegionId>,
    pub chars: Option<CharRange>,
    pub quote_type: Option<QuoteType>,
    pub math_type: Option<MathType>,
    pub citations: Vec<Citation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Caption {
    pub short: Option<Vec<Inline>>,
    pub long: Vec<Block>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ColSpec {
    pub align: Alignment,
    /// Fraction of the region width; None is the default width.
    pub width: Option<Pt>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub attrs: Attrs,
    pub row: u32,
    pub column: u32,
    pub row_span: u32,
    pub col_span: u32,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub attrs: Attrs,
    pub caption: Option<Caption>,
    pub columns: Vec<ColSpec>,
    pub head: Vec<Cell>,
    pub body: Vec<Cell>,
    pub foot: Vec<Cell>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub attrs: Attrs,
    pub caption: Option<Caption>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub id: NodeId,
    pub kind: BlockKind,
    pub attrs: Attrs,
    pub level: Option<u8>,
    pub inlines: Vec<Inline>,
    pub blocks: Vec<Block>,
    pub text: Option<String>,
    pub list: Option<ListAttributes>,
    pub table: Option<Table>,
    pub figure: Option<Figure>,
    pub region: Option<RegionId>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeSpan {
    pub source: SourceRef,
    pub chars: CharRange,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpanTable {
    pub spans: BTreeMap<NodeId, NodeSpan>,
}

impl SpanTable {
    pub fn insert(&mut self, node: NodeId, source: SourceRef, chars: CharRange) {
        self.spans.insert(node, NodeSpan { source, chars });
    }

    #[must_use]
    pub fn get(&self, node: NodeId) -> Option<&NodeSpan> {
        self.spans.get(&node)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    #[default]
    Error,
    Warning,
    Note,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub primary: Option<NodeSpan>,
    pub help: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SemanticDoc {
    pub meta: DocMeta,
    pub blocks: Vec<Block>,
    pub spans: SpanTable,
    pub diagnostics: Vec<Diagnostic>,
}

impl SemanticDoc {
    /// Derive the semantic view from the visual facts.
    ///
    /// This does not change VisualDoc: every block keeps its region id and
    /// every node's source range lives in SpanTable.  Text regions become
    /// Para/Header/CodeBlock blocks; table and figure regions keep an empty
    /// structured shell until the table pass fills their cells; everything
    /// else is an Opaque block that preserves the region and its source.
    #[must_use]
    pub fn from_visual(visual: &VisualDoc) -> Self {
        let mut out = Self::default();
        out.meta
            .insert("pages", MetaValue::String(visual.pages.len().to_string()));
        if let Some(provider) = visual
            .pages
            .iter()
            .flat_map(|page| page.regions.iter())
            .next()
            .map(|region| region.source.provider.clone())
        {
            out.meta
                .insert("source_provider", MetaValue::String(provider));
        }

        let mut next = 1_u32;
        for page in &visual.pages {
            let mut order = page.reading_order.clone();
            for region in &page.regions {
                if !order.contains(&region.id) {
                    order.push(region.id);
                }
            }
            for region_id in order {
                let Some(region) = page.regions.iter().find(|region| region.id == region_id) else {
                    continue;
                };
                out.blocks
                    .push(block_from_region(region, &mut next, &mut out.spans));
            }
        }
        out
    }
}

fn block_from_region(region: &Region, next: &mut NodeId, spans: &mut SpanTable) -> Block {
    let id = take_id(next);
    let attrs = attrs_for_region(region);
    let mut block = Block {
        id,
        attrs,
        region: Some(region.id),
        ..Block::default()
    };

    if let Some(text) = &region.text {
        return text_block(region, text, block, next, spans);
    }

    match region.kind {
        RegionKind::Table => {
            block.kind = BlockKind::Table;
            block.table = Some(Table {
                attrs: block.attrs.clone(),
                ..Table::default()
            });
        }
        RegionKind::Figure => {
            block.kind = BlockKind::Figure;
            block.figure = Some(Figure {
                attrs: block.attrs.clone(),
                ..Figure::default()
            });
        }
        RegionKind::Separator | RegionKind::Background | RegionKind::Form => {
            block.kind = BlockKind::Div;
        }
        RegionKind::Image
        | RegionKind::Chart
        | RegionKind::Drawing
        | RegionKind::Watermark => {
            block.kind = BlockKind::Opaque;
        }
        _ => {
            block.kind = BlockKind::Opaque;
        }
    }
    spans.insert(id, region.source.clone(), CharRange::default());
    block
}

fn text_block(
    region: &Region,
    text: &TextContent,
    mut block: Block,
    next: &mut NodeId,
    spans: &mut SpanTable,
) -> Block {
    block.kind = match region.kind {
        RegionKind::Heading | RegionKind::Title => {
            block.level = Some(1);
            BlockKind::Header
        }
        RegionKind::Code => BlockKind::CodeBlock,
        _ => BlockKind::Para,
    };
    if block.kind == BlockKind::CodeBlock {
        block.text = Some(
            text.lines
                .iter()
                .map(|line| line.chars.iter().filter_map(|ch| ch.unicode).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }

    match region.kind {
        RegionKind::Caption => block.attrs.classes.push("caption".to_string()),
        RegionKind::Footnote | RegionKind::MarginNote => {
            block.attrs.classes.push("footnote".to_string());
        }
        RegionKind::ListItem => block.attrs.classes.push("list_item".to_string()),
        RegionKind::TableCell => block.attrs.classes.push("table_cell".to_string()),
        RegionKind::Formula => block.attrs.classes.push("formula".to_string()),
        RegionKind::Header => block.attrs.classes.push("header".to_string()),
        RegionKind::Footer => block.attrs.classes.push("footer".to_string()),
        RegionKind::PageNumber => block.attrs.classes.push("page_number".to_string()),
        _ => {}
    }

    let mut cursor = 0_u32;
    let mut first_line = true;
    for line in &text.lines {
        if !first_line && cursor > 0 {
            push_inline(
                &mut block.inlines,
                spans,
                next,
                region,
                InlineKind::SoftBreak,
                None,
                CharRange::new(cursor, cursor),
            );
        }
        first_line = false;
        let mut run = String::new();
        let mut run_start = cursor;
        for ch in &line.chars {
            if let Some(value) = ch.unicode {
                if value.is_whitespace() {
                    flush_run(
                        &mut block.inlines,
                        spans,
                        next,
                        region,
                        &mut run,
                        run_start,
                        cursor,
                    );
                    push_inline(
                        &mut block.inlines,
                        spans,
                        next,
                        region,
                        InlineKind::Space,
                        None,
                        CharRange::new(cursor, cursor + 1),
                    );
                    cursor += 1;
                    run_start = cursor;
                } else {
                    if run.is_empty() {
                        run_start = cursor;
                    }
                    run.push(value);
                    cursor += 1;
                }
            } else {
                flush_run(
                    &mut block.inlines,
                    spans,
                    next,
                    region,
                    &mut run,
                    run_start,
                    cursor,
                );
                push_inline(
                    &mut block.inlines,
                    spans,
                    next,
                    region,
                    InlineKind::Opaque,
                    Some(format!("U+{:04X}", ch.code)),
                    CharRange::new(cursor, cursor + 1),
                );
                cursor += 1;
                run_start = cursor;
            }
        }
        flush_run(
            &mut block.inlines,
            spans,
            next,
            region,
            &mut run,
            run_start,
            cursor,
        );
    }

    spans.insert(block.id, region.source.clone(), CharRange::new(0, cursor));
    block
}

fn flush_run(
    inlines: &mut Vec<Inline>,
    spans: &mut SpanTable,
    next: &mut NodeId,
    region: &Region,
    run: &mut String,
    start: u32,
    end: u32,
) {
    if run.is_empty() {
        return;
    }
    let text = std::mem::take(run);
    push_inline(
        inlines,
        spans,
        next,
        region,
        InlineKind::Str,
        Some(text),
        CharRange::new(start, end),
    );
}

fn push_inline(
    inlines: &mut Vec<Inline>,
    spans: &mut SpanTable,
    next: &mut NodeId,
    region: &Region,
    kind: InlineKind,
    text: Option<String>,
    chars: CharRange,
) -> NodeId {
    let id = take_id(next);
    inlines.push(Inline {
        id,
        kind,
        attrs: Attrs::default(),
        text,
        region: Some(region.id),
        chars: Some(chars),
        ..Inline::default()
    });
    spans.insert(id, region.source.clone(), chars);
    id
}

fn take_id(next: &mut NodeId) -> NodeId {
    let id = *next;
    *next = next.saturating_add(1);
    id
}

fn attrs_for_region(region: &Region) -> Attrs {
    let mut attrs = Attrs::new(
        format!("region-{}", region.id),
        vec![region_class(region.kind).to_string()],
    );
    attrs.insert("region_kind", region_class(region.kind));
    attrs.insert("provider", region.source.provider.clone());
    if let Some(label) = &region.raw_label {
        attrs.insert("raw_label", label.clone());
    }
    attrs
}

fn region_class(kind: RegionKind) -> &'static str {
    match kind {
        RegionKind::Document => "document",
        RegionKind::Section => "section",
        RegionKind::Paragraph => "paragraph",
        RegionKind::Text => "text",
        RegionKind::Heading => "heading",
        RegionKind::Title => "title",
        RegionKind::Caption => "caption",
        RegionKind::Footnote => "footnote",
        RegionKind::Reference => "reference",
        RegionKind::List => "list",
        RegionKind::ListItem => "list_item",
        RegionKind::Table => "table",
        RegionKind::TableRow => "table_row",
        RegionKind::TableCell => "table_cell",
        RegionKind::Figure => "figure",
        RegionKind::Form => "form",
        RegionKind::KeyValueArea => "key_value_area",
        RegionKind::Abstract => "abstract",
        RegionKind::Quote => "quote",
        RegionKind::Formula => "formula",
        RegionKind::Code => "code",
        RegionKind::Header => "header",
        RegionKind::Footer => "footer",
        RegionKind::PageNumber => "page_number",
        RegionKind::MarginNote => "margin_note",
        RegionKind::Watermark => "watermark",
        RegionKind::Image => "image",
        RegionKind::Chart => "chart",
        RegionKind::Drawing => "drawing",
        RegionKind::Separator => "separator",
        RegionKind::Background => "background",
        RegionKind::Unknown => "unknown",
    }
}
