# Live model-response cache budget

The optional local model-response cache retains at most 16 MiB of Python
key and response string storage per cache instance, plus bounded dictionary
overhead. The configured entry count is enforced even below ten entries.
Older entries are evicted first; a single response larger than the budget
is not cached. The caller still receives the response normally.

The disk snapshot remains capped separately at 32 MiB. If an older snapshot
cannot fit in the live cache, only a bounded subset warms memory and that
existing file is left byte-for-byte unchanged. This is a cache-only bound
and not a process RAM limit or a cap on the model request itself.
