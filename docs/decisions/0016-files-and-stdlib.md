# ADR 0016: Files with plain-words permission; stdlib in TangoCode

Status: accepted 2026-12-14 (Jason: complete hardening, files,
maximise standard library; no `--` prefixes).
- Program declares `allow files` at the top; runner asks in plain
  English; denied programs get failure values, never crashes.
  read_file/write_file/append_file -> Result, file_exists -> Bool.
- stdlib/*.tc written in TangoCode (text, collections, maths),
  public modules. Known gap: `use "../stdlib/text.tc"` rejected;
  stdlib import path design still needed.
- REVIEW: replace --experimental/--help/--version with plain words.
