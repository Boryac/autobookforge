# Castfolio: author-declared dramatis personae

**Registered native horizontal EPUB candidate.** Real matched native export
checked; visual, reader, imprint, and publication approval remain separate.

The official [Standard Ebooks drama guide](https://standardebooks.org/contribute/how-tos/how-to-conquer-complex-drama-formatting)
treats a cast roster as its own semantic leaf, separate from dialogue in the
acts. The [EPUB structural semantics vocabulary](https://www.w3.org/TR/epub-ssv-11/#partitions)
allows frontmatter on a body or section; [EPUB 3.3 prefix mapping](https://www.w3.org/TR/epub-33/#sec-prefix-attr)
shows the DAISY Z39.98 vocabulary declared at the XHTML root. These are design
references, not copied project source, CSS or book text.

The author declares the exact first chapter title, roster heading, 2-5 ordered
group headings and 1-8 ordered name/role pairs per group, no more than 24
people in a 32 KiB local UTF-8 JSON manifest. Names and roles are separate
physical source lines. The full roster must be unique, contiguous, verbatim
and immediately after the first act title (optional blank lines before it).
Only complete a roster election if actual first-act text follows it. The
helper rejects changed, empty, reordered, duplicate or fenced material. It
does not infer alias, kinship, importance, stage assignments, dialogue
bindings, or role descriptions.

The fragment is a named frontmatter section with a group heading and native
unordered list of actual people; name then role remains linear with no CSS.
On wide screens group labels align on a separate rail, preserving authored
group order. The helper returns the fragment and exact first-act row
ordinals, not invented text or an additional copy of the roster.


Native integration protects exact raw roster rows before ingestion, rejects
other authored layout overlays and requires horizontal EPUB, correction level
0 and no LLM. The reverified first act omits only the roster rows, and a
dedicated XHTML leaf with its own root EPUB vocabulary prefix appears in
spine order immediately before the first act and exactly once in the TOC.

~~~sh
autobookforge convert play.txt --format epub --style castfolio --authored-castfolio cast.json --correct-level 0 --no-llm -o cast-edition
~~~

Use the same input and manifest with --style literary for a native semantic
control. The CLI manifest and option wiring is tested statically; this test
environment lacks Typer and did not run the CLI.

## Matched actual package

A two-act original synthetic source produced an actual Castfolio EPUB and
literary control (20,259 B and 20,629 B, 11 members each). Their roster XHTML,
act XHTML and native nav were byte-identical. The single roster leaf was
1,452 B, SHA-256
987c2e751fc90a41d08ac13bd009c50b10bdc2953b441e81f52c1b362edc30fd.
It contained two authored role groups and three named members, exactly in
source order, without duplicate text in act one. Package parsing confirmed
XHTML semantics, one TOC link and one preceding spine entry. The stylesheet
alone differed among those tested content members. The original TXT was
unchanged and generated files were discarded. Independent EPUBCheck, actual
reader rendering, CSS-off/narrow/large-text tests and print were not run.

## Offline browser projection

Reopened the real native Castfolio cast leaf in the existing offline sanitized
browser harness (Chromium 158.0.8127.108). Eight candidate cases (320/778
nominal px × CSS on/off × 100/200% text) and two normal-text CSS-on literary
controls had no horizontal overflow; all 9/9 sampled nonblank text nodes had
visible geometry. Nominal viewport widths measured 305/763px of content after
the scrollbar. At 778px normal text, the two candidate group heading/list
pairs stayed on shared rows (top offsets 125/126px and 275/276px). The 320px
candidate, CSS-off and literary control each placed the literal name/role
lists below their group headings. Wide 200% used rails, still with no text
truncation, on this fixture. Transient screenshots showed the actual label
rail and ordered group flow. This is not book-wide reading-device, print,
accessibility, or publication certification.

## Independent second manuscript: 《半盏灯以前》

The 1,202-byte author-written three-act proof has SHA-256 `4bea0b7ec5c7dfb440c02e5f6e6ca33f1281dd40cf0a372fe4407e74d57c450c`. It has three authored groups, six named characters, deliberately long group headings and roles, plus independent act prose. The actual Castfolio and Literary editions match byte-for-byte on the standalone roster, navigation, and all three act XHTML leaves. The roster is in the spine immediately before Act I, in the TOC once, and retains the author’s group → name → role order and `frontmatter z3998:dramatis-personae` semantics. The writer’s prose and stage direction stay in the acts. The measured Castfolio was 23,021 bytes (SHA-256 `bde7829149707c11ff6ff301ce3a75b10c73a2cdb04dab831b52fd436aa37952`); Literary was 23,092 bytes (`ce1a3a9b8622b055fc4f8617fbb0351e24b74b04d998750fb68ebff176a0738a`). Archive timestamps can differ between runs.

Before and after the style revision, 20 local Chromium views covered roster and Act I at 320/778 px, CSS on/off, and 100%/200% text size, plus two default-size Literary controls for each leaf. Wide normal text retains its 159 px group rail and 446 px list. At 778 px and 200% text, the first group heading grows from 177 × 244 px to 712 × 61 px, followed by its 712 × 418 px list instead of a 496 × 533 px side column. The ordinary scene’s 320 px left gutter goes from 0 to 14 px at normal text and 27 px at 200%. All measured views had zero horizontal overflow and every sampled text node visible (16/16 roster; 3/3 act). CSS-off reading order was unchanged. Four focused native tests passed. Temporary proof files were disposed; no current dedicated EPUBCheck, physical print, real reading device, or publication sign-off is claimed.
