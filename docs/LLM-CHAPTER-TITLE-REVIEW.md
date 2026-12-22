# Model-assisted chapter title review

The optional Python title task requests suggestions only for blank or numbered
chapters. Model replies never overwrite chapter titles or export metadata.
A short blank chapter still receives its existing deterministic numbered
fallback; a long blank chapter is left as-is by this task.

`TaskResult.data["title_suggestions"]` exposes a sorted, inert review list:
one-based chapter position in the exact input sequence, original title and
proposed title (including its chapter number). These are API-level
suggestions, not approvals, saved author edits, or an editor UI. Review the
title against the current manuscript before applying anything manually.

Each prompt uses exact zero-based input sequence positions. Only a unique
integer ID from that same request and a single-line, nonblank title of at
most 34 Unicode code points are considered. Control, format, surrogate and
Unicode line/paragraph separator characters are refused, not clipped or
silently cleaned. Editors still need to judge context, style and factual
accuracy.
