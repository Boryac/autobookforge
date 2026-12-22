# Stanzapair: bilingual facing stanzas

**Registered native horizontal EPUB candidate.** A matched two-chapter export has been verified.

[TEI verse guidance](https://tei-c.org/release/doc/tei-p5-doc/en/html/CO.html#COve)
treats lines and stanza groups as separate units. [Standard Ebooks verse guidance](https://standardebooks.org/manual/1.7.1/single-page)
shows how explicit line breaks survive styling being disabled. These establish
the structural rationale, not project code or assets to copy.

Parallelfolio pairs prose paragraphs; Interlinearfolio interlaces short
source/translation lines; Versefolio preserves hard lines in a single text.
This proposal pairs 2-4 *whole* stanzas from each language in one exact source
span. A 2-line original can sit beside a 3-line translation without added
filler, line alignment, relabeling or inferred translation. Each authored
pane has explicit language and LTR/RTL. CSS uses equal rails only on wide
screens. Narrow and CSS-off order is pair heading, complete source, then
complete translation. Hard breaks remain real HTML break elements.

Author JSON (at most 32 KiB, local only): schema
autobookforge.author-stanza-pairs.v1, exact chapter_index, pairs. Each pair
has heading, source, translation; each stanza has label, lang, dir and 1-8
literal lines. In source, each authored heading is followed directly by source
label+lines, then translation label+lines, then the next pair. This sequence
is exact and consecutive, no normalized punctuation, tabs, bidi control
characters, guessed pairing, retranslation, invented captions or required
identical line counts. Syntax checks simple language tags, not external
language identification. Source mentions outside the chosen projection stay
ordinary prose. Duplicate/ambiguous anchors, changed order, and code-fenced
material are refused.


Native EPUB export:

~~~sh
autobookforge convert verses.txt --format epub --style stanzapair --authored-stanza-pairs stanzas.json --correct-level 0 --no-llm -o verse-edition
~~~

The pipeline validates the raw span before cleanup, preserves the exact literal
rows, disables smart line merging and scene fallback, and revalidates the
selected chapter before writing. Horizontal EPUB only; mixed authored layout
overlays, segment ornaments, correction and LLM are refused. The same typed
manifest with the literary style is the matched control. CLI option and
loader wiring is checked statically; Typer was unavailable, so no execution
claim is made for the CLI.

An actual synthetic two-chapter export produced a 20,100-byte Stanzapair EPUB
and 20,444-byte literary control, 10 archive members each. The selected
chapter XHTML, second chapter XHTML, TOC, and resolved spine order matched;
only the candidate has its stanza rails stylesheet. The 2,573-byte selected
chapter XHTML had SHA-256
cd8d4bb4e7e3f159dde910c01b65860d64311c5c50ddee96f3590f61505d6ca0.
The markup preserves two English/Arabic pane pairs with opposite authored
directions, 2-to-3 and 3-to-2 line counts, and real line-break nodes. Both
ordinary paragraphs around the projection and the unselected second chapter
matched exactly. Inputs were unchanged and temporary output was disposed.
This verifies semantic narrow/CSS-off order, not measured 320px layout,
target-reader behavior, independent EPUBCheck, print or publication quality.

## Follow-up Chromium geometry

The first narrow CSS projection had a flush edge and unjustifiably stretched
Latin prose. This refinement keeps prose start-aligned and adds 12.8px of
inner gutter per side at nominal 320px/normal text and 24px at 200%. At nominal
778px the normal-text inset was 25.6px; the two panes measure 346px each and
retain their authored LTR/RTL directions on the same row. At 200% they stack
in source→translation order at full 701px width rather than forcing narrow
side-by-side measure. The browser's content widths were 305px and 763px after
scrollbar. CSS-off restores separate hard lines and the same ordered panes.

All eight candidate cases (320/778 × CSS on/off × normal/200% text) and both
normal-text CSS-on literary controls had zero horizontal overflow and 19/19
sampled text nodes produced visible rectangles in Chromium 158.0.8127.108.
The scrolled-to-target screenshots were visually inspected in transient scratch.
The unchanged literary control retained its existing justified prose.
CSS source SHA-256:
0b519414c37c2d12f33e73210e467be20026d8e90047ad12911bc94221d8e7f6.
These are sanitized browser projections of actual archive bytes, not target
EPUB reader or physical print evidence.
