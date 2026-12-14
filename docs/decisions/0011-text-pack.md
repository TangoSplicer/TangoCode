# ADR 0011: Text pack (experimental)

Status: accepted 2026-12-14 (Jason: "Text pack, then module super hardening")

Behind `--experimental text` (repeatable with other packs):
- Interpolation: `"Hello {name}, score {score + 1}"`. `{{` and `}}`
  are literal braces. Interpolated values use their text form;
  Unit and Result values are type errors.
- Built-ins: `split(text, separator) -> List<Text>`,
  `join(list, separator) -> Text`, `trim`, `upper`, `lower`,
  `starts_with`, `ends_with`, `contains(text, part)`,
  `replace(text, from, to)` (overloads list replace by type),
  `parse_int(text) -> Result<Int, Text>`.
- Word principle: plain verbs/names, no abbreviations.
