# Publication credits are explicit

AutoBookForge can create an EPUB without making a claim about its publisher
or imprint. By default the generated package omits `dc:publisher` and the
title page omits the imprint line. A blank string is treated as unspecified.

If a caller provides a nonblank publisher or imprint to `build_epub`,
that declared credit is retained in its proper place: publisher in the OPF,
imprint as escaped visible title-page text. This includes an intentional
AutoBookForge credit if explicitly supplied. The software name in a
processing description is not a publisher credit.

Authored copyright text in the manuscript remains part of the exported
content. The export does not infer rights or validate ownership. Previously
exported EPUBs are not edited.
