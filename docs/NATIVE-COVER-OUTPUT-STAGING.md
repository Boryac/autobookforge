# Preserve the previous generated cover on export failure

Native export creates a sidecar cover in an owned temporary file next to
the requested output. The EPUB reads those exact staged bytes. After the
EPUB writer and structure-check call return, the pipeline atomically replaces
the named PNG. A failed render or interrupted EPUB build leaves the previous
sidecar alone and attempts to remove only the temporary file.
Successful exports still use the same cover and EPUB filenames.

The pair is not a joint transaction. If moving the sidecar fails after the
EPUB was published, the EPUB may already contain its new cover, and the
result does not claim that the old sidecar is the new one. Hard termination
or an OS lock can prevent temporary-file cleanup.

## Native EPUB navigation: non-linear cover reachability

EPUB 3.3 requires non-linear spine items to be reachable by a hyperlink.
The native builder keeps EbookLib's single existing non-linear cover leaf
and adds exactly one EPUB 3 landmarks navigation link with
epub:type=cover to cover.xhtml. The main TOC, spine order, cover image bytes,
cover-image manifest property and legacy cover metadata stay unchanged.
No redundant EPUB 2 guide entry, no second cover, and no entry on coverless
editions. See [EPUB 3.3 spine rules](https://www.w3.org/TR/epub-33/#attrdef-itemref-linear)
and [landmarks navigation](https://www.w3.org/TR/epub-33/#sec-nav-landmarks).

An actual synthetic minimal native PNG-covered book reproduced one
EPUBCheck OPF-096 error before the landmark. On a fresh build after the fix,
the already-installed EPUBCheck v5.4.0 reported 0 fatals, 0 errors, 0 warnings
and 0 informational messages; no formatting suppression or validation bypass.
Executable jar SHA-256:
2146665a124998dc6c908010ffe0d09dc4f4c8014f2c8fd6a1aa11f64c40ac93.
Original failed EPUB SHA-256:
ab4c1cbcd915f2b00d83258f70cc2bdf7d29f50b116f672d42eb03772c639a0b.
Successful checked EPUB SHA-256:
3dd83b54f419669cd0c6083306c6e92d461f2139542e23e1a716ccfb8f2ab468.
These are observed exact artifact receipts, not promised byte-for-byte output
on subsequent builds (package metadata can vary). Both test artifacts were
temporary. The native structural regression covers generated PNG/JPEG paths,
exact reviewed PNG and a coverless control. This is not cover-art or print
approval.
