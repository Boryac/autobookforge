# Web upload request size limits

The Web API limits whole multipart request bodies before FastAPI can pass the over-limit portion to its form parser. Content-Length above the endpoint limit is rejected before entering the application. If a header is absent or the server delivers more bytes, the same limit is checked on incoming ASGI body events. Over-limit requests receive a JSON 413; invalid or conflicting Content-Length headers receive 400. The body count includes field values, multipart headers, and framing, not just the file.

| Endpoint | Maximum whole request |
| --- | ---: |
| POST /api/upload, including author preflight | 32 MiB + 256 KiB |
| Fixed-layout input validation | 12 MiB + 256 KiB |
| Prior EPUB artifact comparison, spine comparison, or chapter comparison | 32 MiB + 64 KiB |
| Offline review response card import | 24 KiB |

Existing per-file/form checks still apply, including a smaller limit for authored preflight and the prior-EPUB file itself. Under the request limit, Starlette can spool data to disk. This is not an OS disk quota, global concurrency budget, timeout, reverse-proxy/server buffer limit, or reservation of disk capacity. Other endpoints are unaffected. Hosting operators should also set server/proxy body, timeout and concurrency controls.
