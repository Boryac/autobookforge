# Preserve the previous EPUB if a new write fails

Native export now writes the new EPUB to one temporary sibling file. Only
after the EPUB writer completes does it atomically replace the requested
filename. A normal write error, including an error from the underlying
EbookLib writer, leaves the previous EPUB intact and attempts to remove the
temporary file. Existing successful same-name exports still replace the
previous EPUB; this is not a versioned-output or backup feature.

A dry run does not create the requested output folder. This change does
not make all outputs a single transaction: cover sidecars and other format
conversions still use their separate existing paths and behavior. A forced
process termination or an OS lock can also leave a staging file; no existing
user files are searched for or cleaned up.
