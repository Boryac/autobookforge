# Preserve authored writing-system joiners and break hints

The default cleaner preserves zero-width non-joiner and joiner (U+200C and
U+200D), which can affect Persian and other writing systems and keep emoji
sequences intact. It also retains intentional line-break instructions:
zero-width space (U+200B), word joiner (U+2060), and soft hyphen (U+00AD).
Legacy BOM remnants (U+FEFF) are still removed.

These code points survive in exported XHTML and in matched exact authored
verse rows. Actual shaping, font coverage and pagination still depend on the
reader; this is text preservation, not proof about a particular device.
