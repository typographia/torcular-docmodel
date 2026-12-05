# torcular-docmodel

Translatable document model for Torcular, the PDF engine from
[Typographia](https://github.com/typographia): char, group and region visual
facts, a Pandoc-shaped semantic document derived from them, and the translation
units built on top.  It is a derived overlay over reader facts, not part of the
core page/text model.

## Layers

- VisualDoc: pages, affine region trees, chars, text lines, paint copies and
  source refs.  Geometry is authoritative.
- SemanticDoc: Block/Inline, Attrs, DocMeta, stable NodeId and a side-table
  SpanTable that maps each node back to its region, source ref and character
  range.  Pandoc kinds are the embedded subset; PDF facts remain additive.
- TransDoc: units, tagged source, placeholders, policy and layout constraints.

Licensed under MIT OR Apache-2.0.
