# Audit explicit EPUB page navigation

```powershell
python tools/check_epub_page_navigation.py book.epub --sha256 EXACT_EPUB_SHA256
```

The local archive audit reads the OPF-declared navigation document and follows an explicitly declared static `page-list` in its own listed order. The supported profile has one flat ordered list with labelled local fragment links. Each destination must be unique in an XHTML spine document, in its body, not explicitly hidden, and declared as `epub:type="pagebreak"` or `role="doc-pagebreak"`. The list must follow the spine and document order, irrespective of how the publisher labels pages. The report contains numbered findings, not links, labels, prose or contents. Nothing is fetched or changed.

Exit 0 reports either `pass` for the audited profile or `not_declared` when no page list is present; absence is not a general accessibility verdict. Exit 1 reports a declared list on hold. Exit 2 reports that the supplied artifact could not be inspected, including mismatched digest or unsupported archive structure. The explicit marker requirement is this local proof profile, not a universal EPUB requirement. The tool does not check whether the source edition called for page navigation, whether the source edition matches the breaks, whether CSS or a device exposes them, or whether the publication conforms.

In the Web conversion result, first verify the exported EPUB under the artifact file receipt, then select **检查 EPUB 页列表**. The optional check reads only the current job's exact verified EPUB bytes and returns the same findings as the CLI. It distinguishes an undeclared list from a successful target check. This is not an accessibility certification or a reader/device test.

References: [W3C EPUB 3.3, the page-list navigation element](https://www.w3.org/TR/epub-33/#sec-nav-pagelist), [W3C EPUB Accessibility 1.1, page navigation](https://www.w3.org/TR/epub-a11y-11/#sec-page-nav).
