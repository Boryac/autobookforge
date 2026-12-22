# Optional byte limit for native manuscript input

For a single native CLI conversion, choose the input limit explicitly.
For example, 32 MiB is 33,554,432 bytes:

```sh
autobookforge convert book.txt --max-source-bytes 33554432 -o output
```

The option belongs to `convert` only. It is not set by the YAML
`--config` option and is not exposed by `watch`, `info`, or the Web UI.
An omitted flag keeps the old behavior.

A caller of the Python pipeline can choose a source admission budget:

```python
options = PipelineOptions(max_source_bytes=8 * 1024 * 1024)
result = pipeline.run("book.txt", options)
```

The example limit is chosen by the caller, not a new application default.
The limit counts bytes in the original file, including any BOM. In bounded
mode a regular file already over the limit is refused before decoding; the
same opened descriptor is also read within at most one extra byte to catch
growth that occurs after its size was observed. No output folder is created
for an admission refusal. Explicit and automatic decoder callers can use
the same `max_source_bytes` argument.

By default the previous native behavior is unchanged. This is an input-read
limit, not a limit on later decoding, parsing, EPUB size, or temporary disk
use, and does not guarantee a concurrent writer leaves the input unchanged.
