# Preflight selected books in a local series

Given an independently retained BLAKE3 digest of the exact `Series.toml` and the book IDs to inspect, run:

```text
abf-series-resolve --batch ABSOLUTE_SERIES_DIRECTORY SERIES_TOML_BLAKE3 BOOK_A BOOK_B
```

The command verifies one declaration and checks only the selected `Bookfile.toml` files against their listed digests. It validates each original and effective Bookfile with the native schema. The summary includes only IDs, original/effective fingerprints, which supported defaults were inherited, and which existing child fields were kept. Output rows follow the order in `Series.toml`, not argument order. An explicitly empty child term list is kept. A duplicate, unknown, missing, stale, or invalid selection withholds the entire output.

This is a read-only preflight for 1–32 explicitly chosen books. Unselected Bookfiles, chapter texts and referenced assets are not opened. A digest only identifies the exact local bytes; it is not an atomic multi-file snapshot or a publication approval. No project file is written, no defaults are saved, and no export starts. The existing non-batch command continues to print the full effective TOML for one book.
