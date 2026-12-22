# P0 Unicode control policy

Invisible does not mean disposable. Preserve characters that carry author meaning. Keep the source unchanged: a cleanup proposal is not an applied edit.

| Scope | Verified behavior |
| --- | --- |
| Join controls (`20a7362`) | Native L1 preserves U+200C ZERO WIDTH NON-JOINER and U+200D ZERO WIDTH JOINER. The regression covers Persian joining and an emoji ZWJ sequence; a separate ordinary U+200B still produces the existing proposal. See [Unicode Core, Chapter 23](https://www.unicode.org/versions/Unicode17.0.0/core-spec/chapter-23/) and [UAX #29](https://www.unicode.org/reports/tr29/). |
| Invisible math operators and Mongolian (`4fde422`) | Native L1 preserves U+2061 FUNCTION APPLICATION, U+2062 INVISIBLE TIMES, U+2063 INVISIBLE SEPARATOR, U+2064 INVISIBLE PLUS, and U+180E MONGOLIAN VOWEL SEPARATOR. The focused test went from six proposals to one; only the ordinary U+200B remained, and applying it preserved the other characters and CRLF. See [UTR #25](https://www.unicode.org/reports/tr25/) and [Unicode Core, Chapter 13, §13.4](https://www.unicode.org/versions/Unicode17.0.0/core-spec/chapter-13/). |
| Authored display math (`6524d30`) | The native engine protects a nonblank literal standalone LaTeX `\[` / `\]` pair within 64 physical lines and 16 KiB, without crossing already protected code/table spans. Focused tests cover exact CRLF, unmatched delimiters, and separate nearby edits. This is not a full LaTeX parser or support for `$$`. |

These are focused native checks. The L1 control-character tests do not establish behavior for the Studio selected-text preview, which currently runs L2.

## Separate proposals, not implemented

- **Bidirectional controls:** [UAX #9](https://www.unicode.org/reports/tr9/) distinguishes directional marks, isolates, embeddings, and overrides. Design a bounded, read-only report with exact source digest, UTF-8 byte spans, and escaped code-point labels. Do not infer malicious intent or emit a deletion from the presence of a control. Any change to existing cleanup rules needs separate tests and approval.
- **Line breaking:** [UAX #14](https://www.unicode.org/reports/tr14/) distinguishes U+200B ZERO WIDTH SPACE (break opportunity), U+2060 WORD JOINER (no break), and U+00AD SOFT HYPHEN (conditional break). The narrow fixes above did not change those policies. U+200B still receives the existing L1 proposal in ordinary text; that is legacy behavior, not a recommendation to remove it everywhere. Evaluate intentional placement and protected spans before any change.
