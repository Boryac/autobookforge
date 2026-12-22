# Explicit chapter labels with full-width digits

Numbered CJK labels such as `第１章 渡口`, `第２回 渔灯`, and
`第１卷 河西` are recognized without replacing their authored digit glyphs.
Explicit English labels such as `Chapter １．Morning` also keep their
authored heading and navigation text.

The parsed number is still used internally, so `第1章` and `第１章`
represent the same number. The existing authored-layout numbering check
rejects that ambiguity rather than guessing which chapter to use. Bare
full-width list digits and Roman numerals are not newly treated as headings.
