# Preserve exact citations during deterministic correction

Use a literal line label such as `引文：`, `原文：`, `原文引录：`, or
`逐字引文：` to retain the cited wording on that physical line. Recognized
rights, ISBN and attribution lines also skip deterministic typo and
statistical correction. Adjacent prose still uses the selected correction
level. Smart line joining does not merge across these line boundaries.

This is a narrow safeguard. It does not infer where a quote or stanza starts,
protect unmarked continuation lines, or promise the export is byte-identical
to the uploaded source. Other options such as whitespace normalization
continue to apply. Review and correct the original explicitly when needed.
