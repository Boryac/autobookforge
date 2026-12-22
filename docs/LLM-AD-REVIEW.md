# Model-assisted ad review

The optional Python ad-filter task keeps model-flagged lines. Its result exposes
`llm_review_line_numbers`: sorted, unique, one-based line numbers into the
exact original input string passed to this task, before rule deletions. It
accepts only integer IDs submitted in the same request. Recommendations are
not approvals; the task does not apply them or modify the original file.

The task's existing deterministic rules may still remove clear watermarks.
Recognized copyright, attribution, legal and ISBN lines, configured protected
words, and recognized quoted/prose URL lines are excluded from those rules
and from model prompts (including adjacent context). This is a conservative
pattern guard, not comprehensive attribution or prose recognition, and does
not change the separate deterministic cleaner used elsewhere. The task
result is an API-level advisory; this change does not add an editor UI.
