# Model cover parameters are review-only

The optional Python cover-parameter task can suggest a local design, but it
cannot replace the cover used for EPUB export. A normal export uses the
same built-in cover rendering route as an export with the model disabled,
including when a request fails. The separate reviewed-cover input is
unchanged.

Export reporting keeps the applied LLM `design` empty. When a suggestion
is available, `llm.design_proposal` contains normalized parameters and
`approved: false`. These parameters are not artwork, a quality verdict,
or permission to render them into the exported book.

For a candidate preview, use the separate author-allowed policy and
rendered comparison documented in
[Guarded Python cover suggestions](VET-PYTHON-COVER-SUGGESTION.md).
Review the actual rendered artifact before approving it. No image model
is called by this task.
