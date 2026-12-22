# Native layout proof queue

This side record covers three narrowly scoped candidate proofs; it does **not** change the registered style count or the central acceptance ledger. All three use original evaluation text and expressly authored structure selections. They use no external art, downloaded fonts, private manuscript, or LLM. The source and manifests below are evaluation inputs, not release content or a claim of rights clearance for other books. Manifests were re-serialized in memory from the exact fixture generators; no source, manifest, EPUB, or screenshot is retained.

## Stanzapair: native pass, browser pending

- Independent three-chapter specimen 《借给风的一盏灯》: 1,455 source bytes, SHA-256 `a2dd9bd0ab771bb6d0200d913bc028506b77a7e0199f9b8d140fc8c27fa7300e`; 1,271-byte selection, `ee7b80af53f55c0807d0427355d7c777f9d672b16141bde8de8807e8310316d7`.
- Actual Stanzapair EPUB: 22,806 bytes, `f54f8fe5edaddc856a1c62ed4dde99b7c6938573adbe434869e81215d1640129`; Literary control: 22,448 bytes, `edca918c1c9fe2cda0e93378ee1c50e5ef46f9041b0459c78f7e8ffc3cf771c0`. All three chapter XHTML files and navigation match byte-for-byte. Paired chapter: `938c6f6631444a2d67a1fba3b8b5a815581035dfd7e79a8cd8cfe4b3f22ad33f`.
- Verified Arabic RTL source before English LTR translation, literal lines with 3:2 and 2:3 counts, `lang`, `xml:lang`, `dir`, and native hard breaks. Two Chinese prose chapters stay ordinary.
- Next: 320/778 px × style on/off × 100%/200% text, paired chapter and ordinary control chapter, plus two normal-size Literary controls for each. Verify visible text, correct base direction and wrapping, facing panes only where they fit, source-first stack, and no horizontal overflow.

## Lexiconfolio: native pass, bidi and visual holds

- Independent Arabic study fixture: 671 source bytes, `cb0ff030baa0096370090875807e7938e738809d162535cdd7ff425c1a56041e`; 950-byte selection, `3b9714f1b70dc1b569c060b6e00d3ade4ccd12c299f840073c93fa535c00fa92`.
- Actual Lexiconfolio EPUB: 24,271 bytes, `e65ab6c8a81914babdb683d5874c14d98ea28e435f5bcd29e9c9994f8d5c9361`; Literary control: 22,829 bytes, `d7591a4b6b80a59e638afa895d6a524e1efce778aef2adc05ddf5aa567ff224e`. Glossary (`b25968c98bc2239af60b347b3127690a81540871f9fea0887be70f97cc74424c`), three chapters and navigation match byte-for-byte. Verified the two terms and all three exact forward/return links; the author’s unselected repeated term stayed unlinked.
- The actual glossary root has `lang=ar` and `xml:lang=ar`, but no `dir`; the literal Arabic term has neither a per-entry language nor direction. This is source evidence, not a measured shaping failure. Mixed Arabic, Latin identifiers and punctuation need editorial/visual review; no automatic inference is authorized.
- Next: 320/896 px × style on/off × 100%/200% text, appendix and linked chapter, plus native Literary controls. At 896 px deliberately test the 50em term-rail activation, long term wrapping, mixed-script punctuation, focus/return semantics, and usable stacked reading when styles are off. The sanitized static browser frame removes link targets; live navigation is separate from its geometry. A separate rendered print or actual device pass remains necessary.

## Chronograph: input prepared only

- Independent three-chapter specimen 《观测站的木匣》: 1,438 source bytes, `45665ac50bc3a0768c7198d06b83c2d6933ec2594dba1c7910d2acbfb74eaa52`; 975-byte selection, `d79c9e5fff1bcd36c0734c03413b14c0b92878934e44dc5651230436946893d2`. Four events intentionally follow the author’s narrative order rather than a sortable calendar sequence. Uncertain dates are literal. This second fixture has not been exported or visually tested.
- Next: actual independent Chronograph/Literary pair; verify the ordered list preserves all four literal date/event pairs, no invented `time` or dates, and the ordinary chapters remain unchanged. 320/896 px × style on/off × 100%/200% plus the same Literary controls. Use 896 px rather than 778 px to exercise the 49em axis rule. Check alternating markers and axis for stray overlaps, measured record width at enlarged text, and sequential fallback.

No browser check has yet passed for these specific independent fixtures. These findings do not certify browser interaction, an installed e-reader, EPUBCheck, print, publication quality, or any LLM output. Archive timestamps can vary; exact data checks are separate from complete archive digests.
