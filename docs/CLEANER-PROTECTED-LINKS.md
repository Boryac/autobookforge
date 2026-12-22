# Keep authored links during text cleaning

AutoBookForge still removes clear promotional watermarks and known ad contact
lines when ad removal is enabled. A clean now preserves URLs in recognized
copyright, ISBN, attribution, open-license and equivalent notice lines, plus
ordinary links in recognized quoted speech or Markdown-link contexts. Custom
`protect_words` settings protect both complete lines and their inline links.

This is a conservative pattern check, not an attribution-rights judgment or
complete recognition of every prose context. Explicit promo introductions
such as “更多精彩” and ordinary ad rules still apply. Removing ads is separate
from smart line joining, whitespace normalization and paragraph indentation.
When manuscript fidelity matters, preview cleaning differences before
approving a separate revised copy.
