//! Derived semantic document: a Pandoc-shaped view over VisualDoc.
//!
//! The visual facts stay authoritative.  This module adds stable NodeId values,
//! attributes, a document metadata map, and an out-of-band SpanTable that maps
//! a semantic node back to its region, source ref and character range.  It is
//! deliberately derived: core reader crates do not depend on it, and the
//! translation layer can rebuild it without changing reader output.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::attrs::Attrs;
use crate::geometry::Pt;
use crate::visual::{Region, RegionId, RegionKind, SourceRef, TextContent, VisualDoc};

/// A stable semantic-node id.  It survives line breaking and serialization.
pub type NodeId = u32;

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PandocProjection {
    pub node: NodeId,
    pub pandoc_kind: String,
    pub semantic_kind: String,
    pub visual_region: Option<RegionId>,
    pub source: Option<SourceRef>,
    pub extras: Vec<String>,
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
            let by_id: BTreeMap<RegionId, &Region> = page
                .regions
                .iter()
                .map(|region| (region.id, region))
                .collect();
            let mut roots: Vec<RegionId> = Vec::new();
            for region_id in &page.reading_order {
                if let Some(region) = by_id.get(region_id) {
                    if is_root(region, &by_id) && !roots.contains(region_id) {
                        roots.push(*region_id);
                    }
                }
            }
            for region in &page.regions {
                if is_root(region, &by_id) && !roots.contains(&region.id) {
                    roots.push(region.id);
                }
            }
            for region_id in roots {
                let Some(region) = by_id.get(&region_id) else {
                    continue;
                };
                out.blocks.push(block_from_region(
                    region,
                    &by_id,
                    &mut next,
                    &mut out.spans,
                    0,
                ));
            }
        }
        out
    }
}

const MAX_REGION_DEPTH: usize = 64;

fn is_root(region: &Region, by_id: &BTreeMap<RegionId, &Region>) -> bool {
    region
        .parent
        .map_or(true, |parent| !by_id.contains_key(&parent))
}

fn children_of<'a>(region: &Region, by_id: &BTreeMap<RegionId, &'a Region>) -> Vec<&'a Region> {
    let mut seen = BTreeSet::new();
    let mut children = Vec::new();
    for id in &region.children {
        if let Some(child) = by_id.get(id) {
            if seen.insert(*id) {
                children.push(*child);
            }
        }
    }
    for child in by_id.values() {
        if child.parent == Some(region.id) && seen.insert(child.id) {
            children.push(*child);
        }
    }
    children
}

fn block_from_region(
    region: &Region,
    by_id: &BTreeMap<RegionId, &Region>,
    next: &mut NodeId,
    spans: &mut SpanTable,
    depth: usize,
) -> Block {
    let id = take_id(next);
    let attrs = attrs_for_region(region);
    if depth >= MAX_REGION_DEPTH {
        let block = Block {
            id,
            kind: BlockKind::Opaque,
            attrs,
            region: Some(region.id),
            ..Block::default()
        };
        spans.insert(id, region.source.clone(), CharRange::default());
        return block;
    }

    match region.kind {
        RegionKind::Table => {
            return table_block(region, by_id, id, attrs, next, spans, depth);
        }
        RegionKind::Figure => {
            return figure_block(region, by_id, id, attrs, next, spans, depth);
        }
        _ => {}
    }

    let children = children_of(region, by_id);
    let mut block = Block {
        id,
        attrs,
        region: Some(region.id),
        ..Block::default()
    };

    if let Some(text) = &region.text {
        block = text_block(region, text, block, next, spans);
    } else {
        block.kind = match region.kind {
            RegionKind::Quote => BlockKind::BlockQuote,
            RegionKind::Section
            | RegionKind::Document
            | RegionKind::List
            | RegionKind::Form
            | RegionKind::KeyValueArea
            | RegionKind::Abstract => BlockKind::Div,
            _ => BlockKind::Opaque,
        };
        spans.insert(id, region.source.clone(), CharRange::default());
    }

    for child in children {
        block
            .blocks
            .push(block_from_region(child, by_id, next, spans, depth + 1));
    }
    block
}

fn table_block(
    region: &Region,
    by_id: &BTreeMap<RegionId, &Region>,
    id: NodeId,
    attrs: Attrs,
    next: &mut NodeId,
    spans: &mut SpanTable,
    depth: usize,
) -> Block {
    let children = children_of(region, by_id);
    let caption = children
        .iter()
        .find(|child| child.kind == RegionKind::Caption)
        .map(|child| caption_from_region(child, by_id, next, spans, depth + 1));

    let rows: Vec<&Region> = children
        .iter()
        .filter(|child| child.kind == RegionKind::TableRow)
        .copied()
        .collect();
    let mut head = Vec::new();
    let mut body = Vec::new();
    let mut foot = Vec::new();
    let mut columns = 0usize;
    if rows.is_empty() {
        let direct: Vec<&Region> = children
            .iter()
            .filter(|child| child.kind == RegionKind::TableCell)
            .copied()
            .collect();
        columns = direct.len();
        for (column, cell) in direct.iter().enumerate() {
            let cell = cell_from_region(cell, by_id, next, spans, 0, column as u32, depth + 1);
            columns = columns.max(column + cell.col_span as usize);
            body.push(cell);
        }
    } else {
        for (row_index, row) in rows.iter().enumerate() {
            let row_cells: Vec<&Region> = children_of(row, by_id)
                .into_iter()
                .filter(|child| child.kind == RegionKind::TableCell)
                .collect();
            columns = columns.max(row_cells.len());
            let bucket = table_row_bucket(row);
            for (column, cell) in row_cells.iter().enumerate() {
                let cell = cell_from_region(
                    cell,
                    by_id,
                    next,
                    spans,
                    row_index as u32,
                    column as u32,
                    depth + 1,
                );
                columns = columns.max(column + cell.col_span as usize);
                match bucket {
                    0 => head.push(cell),
                    2 => foot.push(cell),
                    _ => body.push(cell),
                }
            }
        }
    }

    let table = Table {
        attrs: attrs.clone(),
        caption,
        columns: vec![ColSpec::default(); columns],
        head,
        body,
        foot,
    };
    let block = Block {
        id,
        kind: BlockKind::Table,
        attrs,
        table: Some(table),
        region: Some(region.id),
        ..Block::default()
    };
    spans.insert(id, region.source.clone(), CharRange::default());
    block
}

fn table_row_bucket(row: &Region) -> u8 {
    let label = row
        .attrs
        .as_ref()
        .and_then(|attrs| attrs.get("role"))
        .or(row.raw_label.as_deref())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if label.contains("head") {
        0
    } else if label.contains("foot") {
        2
    } else {
        1
    }
}

fn caption_from_region(
    region: &Region,
    by_id: &BTreeMap<RegionId, &Region>,
    next: &mut NodeId,
    spans: &mut SpanTable,
    depth: usize,
) -> Caption {
    let short = region
        .attrs
        .as_ref()
        .and_then(|attrs| attrs.get("short_caption"))
        .map(|text| {
            let id = take_id(next);
            let chars = CharRange::default();
            let inline = Inline {
                id,
                kind: InlineKind::Str,
                attrs: attrs_for_region(region),
                text: Some(text.to_string()),
                region: Some(region.id),
                chars: Some(chars),
                ..Inline::default()
            };
            spans.insert(id, region.source.clone(), chars);
            vec![inline]
        });
    Caption {
        short,
        long: vec![block_from_region(region, by_id, next, spans, depth + 1)],
    }
}

fn cell_from_region(
    region: &Region,
    by_id: &BTreeMap<RegionId, &Region>,
    next: &mut NodeId,
    spans: &mut SpanTable,
    row: u32,
    column: u32,
    depth: usize,
) -> Cell {
    let attrs = attrs_for_region(region);
    let mut blocks = Vec::new();
    if let Some(text) = &region.text {
        let id = take_id(next);
        let mut block = Block {
            id,
            attrs: attrs.clone(),
            region: Some(region.id),
            ..Block::default()
        };
        block = text_block(region, text, block, next, spans);
        blocks.push(block);
    }
    for child in children_of(region, by_id) {
        blocks.push(block_from_region(child, by_id, next, spans, depth + 1));
    }
    let row_span = region
        .attrs
        .as_ref()
        .and_then(|attrs| attrs.get("rowspan"))
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1);
    let col_span = region
        .attrs
        .as_ref()
        .and_then(|attrs| attrs.get("colspan"))
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1);
    Cell {
        attrs,
        row,
        column,
        row_span,
        col_span,
        blocks,
    }
}

fn figure_block(
    region: &Region,
    by_id: &BTreeMap<RegionId, &Region>,
    id: NodeId,
    attrs: Attrs,
    next: &mut NodeId,
    spans: &mut SpanTable,
    depth: usize,
) -> Block {
    let children = children_of(region, by_id);
    let caption = children
        .iter()
        .find(|child| child.kind == RegionKind::Caption)
        .map(|child| caption_from_region(child, by_id, next, spans, depth + 1));
    let blocks = children
        .iter()
        .filter(|child| child.kind != RegionKind::Caption)
        .map(|child| block_from_region(child, by_id, next, spans, depth + 1))
        .collect();
    let figure = Figure {
        attrs: attrs.clone(),
        caption,
        blocks,
    };
    let block = Block {
        id,
        kind: BlockKind::Figure,
        attrs,
        figure: Some(figure),
        region: Some(region.id),
        ..Block::default()
    };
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
                .map(|line| {
                    line.chars
                        .iter()
                        .filter_map(|ch| ch.unicode)
                        .collect::<String>()
                })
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeRef<'a> {
    Block(&'a Block),
    Inline(&'a Inline),
}

impl NodeRef<'_> {
    #[must_use]
    pub fn id(self) -> NodeId {
        match self {
            Self::Block(block) => block.id,
            Self::Inline(inline) => inline.id,
        }
    }
}

impl SemanticDoc {
    /// Walk every block and inline in document order.
    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(NodeRef<'a>)) {
        for block in &self.blocks {
            walk_block(block, visit);
        }
    }

    /// Walk only the block tree, including table-cell and figure blocks.
    pub fn walk_blocks<'a>(&'a self, visit: &mut impl FnMut(&'a Block)) {
        for block in &self.blocks {
            walk_block_only(block, visit);
        }
    }

    /// Walk every inline, including note blocks and citation affixes.
    pub fn walk_inlines<'a>(&'a self, visit: &mut impl FnMut(&'a Inline)) {
        for block in &self.blocks {
            walk_block_inlines(block, visit);
        }
    }
}

fn walk_block<'a>(block: &'a Block, visit: &mut impl FnMut(NodeRef<'a>)) {
    visit(NodeRef::Block(block));
    for inline in &block.inlines {
        walk_inline(inline, visit);
    }
    for child in &block.blocks {
        walk_block(child, visit);
    }
    if let Some(table) = &block.table {
        if let Some(caption) = &table.caption {
            walk_caption(caption, visit);
        }
        for cell in table.head.iter().chain(&table.body).chain(&table.foot) {
            for child in &cell.blocks {
                walk_block(child, visit);
            }
        }
    }
    if let Some(figure) = &block.figure {
        if let Some(caption) = &figure.caption {
            walk_caption(caption, visit);
        }
        for child in &figure.blocks {
            walk_block(child, visit);
        }
    }
}

fn walk_inline<'a>(inline: &'a Inline, visit: &mut impl FnMut(NodeRef<'a>)) {
    visit(NodeRef::Inline(inline));
    for child in &inline.inlines {
        walk_inline(child, visit);
    }
    for block in &inline.blocks {
        walk_block(block, visit);
    }
    for citation in &inline.citations {
        for child in &citation.prefix {
            walk_inline(child, visit);
        }
        for child in &citation.suffix {
            walk_inline(child, visit);
        }
    }
}

fn walk_caption<'a>(caption: &'a Caption, visit: &mut impl FnMut(NodeRef<'a>)) {
    if let Some(short) = &caption.short {
        for inline in short {
            walk_inline(inline, visit);
        }
    }
    for block in &caption.long {
        walk_block(block, visit);
    }
}

fn walk_block_only<'a>(block: &'a Block, visit: &mut impl FnMut(&'a Block)) {
    visit(block);
    for child in &block.blocks {
        walk_block_only(child, visit);
    }
    if let Some(table) = &block.table {
        for cell in table.head.iter().chain(&table.body).chain(&table.foot) {
            for child in &cell.blocks {
                walk_block_only(child, visit);
            }
        }
    }
    if let Some(figure) = &block.figure {
        for child in &figure.blocks {
            walk_block_only(child, visit);
        }
    }
}

fn walk_block_inlines<'a>(block: &'a Block, visit: &mut impl FnMut(&'a Inline)) {
    for inline in &block.inlines {
        walk_inline_only(inline, visit);
    }
    for child in &block.blocks {
        walk_block_inlines(child, visit);
    }
    if let Some(table) = &block.table {
        if let Some(caption) = &table.caption {
            walk_caption_inlines(caption, visit);
        }
        for cell in table.head.iter().chain(&table.body).chain(&table.foot) {
            for child in &cell.blocks {
                walk_block_inlines(child, visit);
            }
        }
    }
    if let Some(figure) = &block.figure {
        if let Some(caption) = &figure.caption {
            walk_caption_inlines(caption, visit);
        }
        for child in &figure.blocks {
            walk_block_inlines(child, visit);
        }
    }
}

fn walk_inline_only<'a>(inline: &'a Inline, visit: &mut impl FnMut(&'a Inline)) {
    visit(inline);
    for child in &inline.inlines {
        walk_inline_only(child, visit);
    }
    for block in &inline.blocks {
        walk_block_inlines(block, visit);
    }
    for citation in &inline.citations {
        for child in &citation.prefix {
            walk_inline_only(child, visit);
        }
        for child in &citation.suffix {
            walk_inline_only(child, visit);
        }
    }
}

fn walk_caption_inlines<'a>(caption: &'a Caption, visit: &mut impl FnMut(&'a Inline)) {
    if let Some(short) = &caption.short {
        for inline in short {
            walk_inline_only(inline, visit);
        }
    }
    for block in &caption.long {
        walk_block_inlines(block, visit);
    }
}

impl SemanticDoc {
    /// One projection row per semantic block and inline.
    ///
    /// The row records the Pandoc kind, the Torcular kind, the visual region
    /// and the node's source span.  Extra facts (region, chars, table, figure,
    /// note, citations) are listed so a consumer can see what Torcular adds
    /// beyond the embedded Pandoc subset.
    #[must_use]
    pub fn projections(&self) -> Vec<PandocProjection> {
        let mut out = Vec::new();
        self.walk(&mut |node| match node {
            NodeRef::Block(block) => out.push(PandocProjection {
                node: block.id,
                pandoc_kind: block_pandoc_kind(block.kind).to_string(),
                semantic_kind: snake_case(&format!("{:?}", block.kind)),
                visual_region: block.region,
                source: self.spans.get(block.id).map(|span| span.source.clone()),
                extras: block_extras(block),
            }),
            NodeRef::Inline(inline) => out.push(PandocProjection {
                node: inline.id,
                pandoc_kind: inline_pandoc_kind(inline.kind).to_string(),
                semantic_kind: snake_case(&format!("{:?}", inline.kind)),
                visual_region: inline.region,
                source: self.spans.get(inline.id).map(|span| span.source.clone()),
                extras: inline_extras(inline),
            }),
        });
        out
    }
}

fn block_pandoc_kind(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::RawPdf | BlockKind::Opaque => "raw_block",
        BlockKind::Plain => "plain",
        BlockKind::Para => "para",
        BlockKind::LineBlock => "line_block",
        BlockKind::CodeBlock => "code_block",
        BlockKind::BlockQuote => "block_quote",
        BlockKind::OrderedList => "ordered_list",
        BlockKind::BulletList => "bullet_list",
        BlockKind::DefinitionList => "definition_list",
        BlockKind::Header => "header",
        BlockKind::HorizontalRule => "horizontal_rule",
        BlockKind::Table => "table",
        BlockKind::Figure => "figure",
        BlockKind::Div => "div",
    }
}

fn inline_pandoc_kind(kind: InlineKind) -> &'static str {
    match kind {
        InlineKind::RawPdf | InlineKind::Opaque => "raw_inline",
        InlineKind::Str => "str",
        InlineKind::Emph => "emph",
        InlineKind::Underline => "underline",
        InlineKind::Strong => "strong",
        InlineKind::Strikeout => "strikeout",
        InlineKind::Superscript => "superscript",
        InlineKind::Subscript => "subscript",
        InlineKind::SmallCaps => "small_caps",
        InlineKind::Quoted => "quoted",
        InlineKind::Cite => "cite",
        InlineKind::Code => "code",
        InlineKind::Space => "space",
        InlineKind::SoftBreak => "soft_break",
        InlineKind::LineBreak => "line_break",
        InlineKind::Math => "math",
        InlineKind::Link => "link",
        InlineKind::Image => "image",
        InlineKind::Note => "note",
        InlineKind::Span => "span",
    }
}

fn block_extras(block: &Block) -> Vec<String> {
    let mut extras = Vec::new();
    if block.region.is_some() {
        extras.push("region".to_string());
    }
    if !block.blocks.is_empty() {
        extras.push("blocks".to_string());
    }
    if block.list.is_some() {
        extras.push("list".to_string());
    }
    if block.table.is_some() {
        extras.push("table".to_string());
    }
    if block.figure.is_some() {
        extras.push("figure".to_string());
    }
    extras
}

fn inline_extras(inline: &Inline) -> Vec<String> {
    let mut extras = Vec::new();
    if inline.region.is_some() {
        extras.push("region".to_string());
    }
    if inline.chars.is_some() {
        extras.push("chars".to_string());
    }
    if !inline.blocks.is_empty() {
        extras.push("blocks".to_string());
    }
    if !inline.citations.is_empty() {
        extras.push("citations".to_string());
    }
    extras
}

fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (index, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if index != 0 {
                out.push('_');
            }
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}
