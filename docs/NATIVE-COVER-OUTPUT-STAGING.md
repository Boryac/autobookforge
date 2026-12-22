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
