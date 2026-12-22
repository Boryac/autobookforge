# Model-assisted table of contents review

Optional TOC review is off by default. When enabled, the model receives
chapter headings and lengths but does not edit chapter titles, levels, or the
exported navigation. The deterministic chapter structure remains in force.

At the task API, `TaskResult.data["toc_suggestions"]` returns original and
proposed titles and levels with one-based input chapter positions. A proposed
parent, if present, refers to an earlier position in the same submitted batch.
No parent position means the model supplied no usable parent suggestion, not
that the system verified an actual root. The list does not certify an overall
hierarchy, detect visits to actual reader targets, or provide editing UI.
Review recommendations against the source before incorporating them.

Duplicate IDs, IDs outside the exact request, malformed levels and unsafe
or multiline title strings are ignored. A single run examines at most 300
input positions. These bounds are not a judgment about editorial merit.
