//! Build translation units from the derived semantic tree.
//!
//! A unit is the smallest translatable piece the writer will place and the
//! provider will translate.  It points at one semantic Block (and through it
//! at the region and source span), carries tagged text and placeholders, and
//! keeps the region's layout constraints.

use std::collections::BTreeMap;

use crate::semantic::{Block, BlockKind, Inline, InlineKind, SemanticDoc};
use crate::translate::{
    LayoutBox, OverflowPolicy, Placeholder, PlaceholderKind, Policy, PolicyAction, TaggedText,
    TransDoc, TransUnit, UnitId, UnitKind, UnitStatus,
};
use crate::visual::{Region, RegionId, TextAlign, VisualDoc, WritingMode};

impl TransDoc {
    /// Project every translatable semantic block into a translation unit.
    ///
    /// Table cells and figure captions/children are walked recursively.  A
    /// unit keeps its semantic NodeId, the source region ids, the tagged
    /// source text and the region's layout constraints; target text and
    /// placement are left to later passes.
    #[must_use]
    pub fn from_semantic(semantic: &SemanticDoc, visual: &VisualDoc) -> Self {
        let mut regions: BTreeMap<RegionId, &Region> = BTreeMap::new();
        for page in &visual.pages {
            for region in &page.regions {
                regions.insert(region.id, region);
            }
        }
        let mut units = Vec::new();
        let mut next_unit: UnitId = 1;
        let mut next_placeholder: u32 = 1;
        for block in &semantic.blocks {
            collect_block(
                block,
                semantic,
                &regions,
                &mut units,
                &mut next_unit,
                &mut next_placeholder,
            );
        }
        Self {
            units,
            grids: Vec::new(),
            pairs: Vec::new(),
            target_language: None,
        }
    }
}

fn collect_block(
    block: &Block,
    semantic: &SemanticDoc,
    regions: &BTreeMap<RegionId, &Region>,
    units: &mut Vec<TransUnit>,
    next_unit: &mut UnitId,
    next_placeholder: &mut u32,
) {
    match block.kind {
        BlockKind::Table => {
            if let Some(table) = &block.table {
                if let Some(caption) = &table.caption {
                    for child in &caption.long {
                        collect_block(
                            child,
                            semantic,
                            regions,
                            units,
                            next_unit,
                            next_placeholder,
                        );
                    }
                }
                for cell in table.head.iter().chain(&table.body).chain(&table.foot) {
                    for child in &cell.blocks {
                        collect_block(
                            child,
                            semantic,
                            regions,
                            units,
                            next_unit,
                            next_placeholder,
                        );
                    }
                }
            }
            return;
        }
        BlockKind::Figure => {
            if let Some(figure) = &block.figure {
                if let Some(caption) = &figure.caption {
                    for child in &caption.long {
                        collect_block(
                            child,
                            semantic,
                            regions,
                            units,
                            next_unit,
                            next_placeholder,
                        );
                    }
                }
                for child in &figure.blocks {
                    collect_block(
                        child,
                        semantic,
                        regions,
                        units,
                        next_unit,
                        next_placeholder,
                    );
                }
            }
            return;
        }
        BlockKind::Div | BlockKind::BlockQuote => {
            if !block.inlines.is_empty() {
                push_unit(
                    block,
                    semantic,
                    regions,
                    units,
                    next_unit,
                    next_placeholder,
                );
            }
            for child in &block.blocks {
                collect_block(
                    child,
                    semantic,
                    regions,
                    units,
                    next_unit,
                    next_placeholder,
                );
            }
            return;
        }
        _ => {}
    }

    if !block.inlines.is_empty() {
        push_unit(
            block,
            semantic,
            regions,
            units,
            next_unit,
            next_placeholder,
        );
    }
    for child in &block.blocks {
        collect_block(
            child,
            semantic,
            regions,
            units,
            next_unit,
            next_placeholder,
        );
    }
}

fn push_unit(
    block: &Block,
    semantic: &SemanticDoc,
    regions: &BTreeMap<RegionId, &Region>,
    units: &mut Vec<TransUnit>,
    next_unit: &mut UnitId,
    next_placeholder: &mut u32,
) {
    let Some(region_id) = block.region else {
        return;
    };
    let Some(region) = regions.get(&region_id) else {
        return;
    };
    let source = tagged_text(block, semantic, region, next_placeholder);
    if source.plain.trim().is_empty() && source.placeholders.is_empty() {
        return;
    }
    let kind = unit_kind(block, region);
    let policy = policy_for(kind);
    let size = region
        .text
        .as_ref()
        .and_then(|text| text.lines.first())
        .and_then(|line| line.chars.first())
        .map_or(0.0, |ch| ch.size);
    let status = if policy.action == PolicyAction::Skip {
        UnitStatus::Skipped
    } else {
        UnitStatus::Pending
    };
    let unit = TransUnit {
        id: *next_unit,
        page: region.source.page,
        regions: vec![region.id],
        node: Some(block.id),
        kind,
        size,
        source,
        target: None,
        style: region.text.as_ref().map_or_else(Default::default, |text| text.style),
        constraints: layout_box(region),
        status,
        continuation: None,
        policy,
        provenance: vec![region.source.clone()],
        word_slots: Vec::new(),
        cell: None,
        line_anchored: false,
        vertical: false,
        breadcrumbs: Vec::new(),
        token_estimate: None,
    };
    *next_unit = next_unit.saturating_add(1);
    units.push(unit);
}

fn tagged_text(
    block: &Block,
    semantic: &SemanticDoc,
    region: &Region,
    next_placeholder: &mut u32,
) -> TaggedText {
    let mut plain = String::new();
    let mut placeholders = Vec::new();
    collect_inlines(
        &block.inlines,
        semantic,
        region,
        &mut plain,
        &mut placeholders,
        next_placeholder,
    );
    TaggedText {
        plain,
        spans: Vec::new(),
        placeholders,
    }
}

fn collect_inlines(
    inlines: &[Inline],
    semantic: &SemanticDoc,
    region: &Region,
    plain: &mut String,
    placeholders: &mut Vec<Placeholder>,
    next_placeholder: &mut u32,
) {
    for inline in inlines {
        match inline.kind {
            InlineKind::Str => {
                if let Some(text) = &inline.text {
                    plain.push_str(text);
                }
            }
            InlineKind::Space | InlineKind::SoftBreak => plain.push(' '),
            InlineKind::LineBreak => plain.push('\n'),
            InlineKind::Emph
            | InlineKind::Underline
            | InlineKind::Strong
            | InlineKind::Strikeout
            | InlineKind::Superscript
            | InlineKind::Subscript
            | InlineKind::SmallCaps
            | InlineKind::Quoted
            | InlineKind::Span
            | InlineKind::Link => collect_inlines(
                &inline.inlines,
                semantic,
                region,
                plain,
                placeholders,
                next_placeholder,
            ),
            InlineKind::Code
            | InlineKind::Math
            | InlineKind::RawPdf
            | InlineKind::Opaque
            | InlineKind::Cite
            | InlineKind::Note
            | InlineKind::Image => {
                let kind = placeholder_kind(inline.kind);
                let text = inline
                    .text
                    .clone()
                    .or_else(|| inline.target.as_ref().map(|target| target.url.clone()))
                    .unwrap_or_default();
                let source = semantic
                    .spans
                    .get(inline.id)
                    .map_or_else(|| region.source.clone(), |span| span.source.clone());
                placeholders.push(Placeholder {
                    id: *next_placeholder,
                    kind,
                    text,
                    offset: plain.chars().count() as u32,
                    source,
                });
                *next_placeholder = (*next_placeholder).saturating_add(1);
            }
        }
    }
}

fn placeholder_kind(kind: InlineKind) -> PlaceholderKind {
    match kind {
        InlineKind::Math => PlaceholderKind::Formula,
        InlineKind::Code => PlaceholderKind::Code,
        InlineKind::Cite => PlaceholderKind::Citation,
        InlineKind::Image => PlaceholderKind::Image,
        InlineKind::Link => PlaceholderKind::Link,
        InlineKind::RawPdf
        | InlineKind::Opaque
        | InlineKind::Note
        | _ => PlaceholderKind::Other,
    }
}

fn unit_kind(block: &Block, region: &Region) -> UnitKind {
    match region.kind {
        crate::visual::RegionKind::Heading | crate::visual::RegionKind::Title => UnitKind::Heading,
        crate::visual::RegionKind::Caption => UnitKind::Caption,
        crate::visual::RegionKind::Footnote | crate::visual::RegionKind::MarginNote => {
            UnitKind::Footnote
        }
        crate::visual::RegionKind::Reference => UnitKind::Reference,
        crate::visual::RegionKind::ListItem => UnitKind::ListItem,
        crate::visual::RegionKind::TableCell => UnitKind::TableCell,
        crate::visual::RegionKind::Code => UnitKind::Code,
        crate::visual::RegionKind::Formula => UnitKind::Formula,
        crate::visual::RegionKind::Header => UnitKind::Header,
        crate::visual::RegionKind::Footer => UnitKind::Footer,
        crate::visual::RegionKind::PageNumber => UnitKind::PageNumber,
        _ => match block.kind {
            BlockKind::Header => UnitKind::Heading,
            BlockKind::CodeBlock => UnitKind::Code,
            _ => UnitKind::Paragraph,
        },
    }
}

fn policy_for(kind: UnitKind) -> Policy {
    match kind {
        UnitKind::Header | UnitKind::Footer | UnitKind::PageNumber => Policy {
            action: PolicyAction::Skip,
            reason: Some("page furniture".to_string()),
        },
        UnitKind::Code | UnitKind::Formula => Policy {
            action: PolicyAction::Skip,
            reason: Some("non-translatable source".to_string()),
        },
        _ => Policy {
            action: PolicyAction::Translate,
            reason: None,
        },
    }
}

fn layout_box(region: &Region) -> LayoutBox {
    let align = region.text.as_ref().map_or(TextAlign::Left, |text| text.align);
    let direction = region
        .text
        .as_ref()
        .map_or(WritingMode::Horizontal, |text| text.writing_mode);
    let leading = region.text.as_ref().map_or(0.0, |text| text.leading);
    LayoutBox {
        rect: region.bbox,
        frame: region.frame,
        align,
        direction,
        leading,
        min_size: None,
        max_size: None,
        overflow: OverflowPolicy::Shrink,
    }
}
