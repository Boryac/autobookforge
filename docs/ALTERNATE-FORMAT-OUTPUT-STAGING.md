# Save MOBI and AZW3 only after the converter finishes

AutoBookForge gives Calibre a temporary filename beside the requested
MOBI or AZW3, using the same format extension. A successful command must
produce a nonempty regular file before it replaces the requested output.
The converter's unused normal console output is discarded; failure messages
still include a short excerpt of the error output.

A failed or timed-out conversion leaves any prior derivative unchanged
and attempts to remove only its own staging file. It does not delete an
existing EPUB, other derivatives, or unrelated files. Forced termination
or an OS lock can prevent temporary-file cleanup. This is not a validation
of the format's contents, a version history, or a disk quota.
