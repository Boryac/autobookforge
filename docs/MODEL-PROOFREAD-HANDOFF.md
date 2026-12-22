# Turn model proofreading notes into an author-reviewed copy

This offline step is for applying a few suggestions you have already checked,
without changing the manuscript used for export. It creates a preview, not an
approval or a revised book.

1. Keep a local JSON review containing only the proposed literal edits:

   ```json
   {
     "schema": "autobookforge.model-proofread-review.v1",
     "source_sha256": "<SHA-256 of the original TXT bytes>",
     "suggestions": [
       {"id": 20, "paragraph": 2, "original": "危笑", "replacement": "微笑"}
     ]
   }
   ```

   Number paragraphs from 1 by counting nonblank physical lines in the **raw
   TXT** (headings count; blank lines do not). Recheck the exact text and
   paragraph yourself. The in-memory pipeline advisory uses post-cleaning
   chapter offsets, which cannot be copied into this field or reconstructed
   automatically. No model or network access is required.

2. Review the JSON, compute its exact SHA-256, and select only the IDs you want:

   ```sh
   python tools/propose_model_proofread_edits.py book.txt model-review.json preview.json --review-sha256 REVIEW_SHA256 --select 20
   ```

3. Read the before/after paragraphs in `preview.json`; to accept those exact
   changes, use the existing approval command with a **new** filename:

   ```sh
   python tools/editorial_proposal.py approve book.txt preview.json reviewed-copy.txt
   ```

Up to 32 candidate notes and eight selected edits in distinct paragraphs are
allowed. Each original must be a single exact match in its declared paragraph.
The adapter refuses changed source or review bytes, duplicate IDs, ambiguous
matches, multiline text, hidden controls and replacements longer than 40
Unicode code points. BOM and LF/CRLF are preserved in the approved copy.
A digest checks bytes, not authorship or correctness. Neither command
overwrites existing files, uploads, or approves publication.

## Inspect before proposing any edit

    python tools/propose_model_proofread_edits.py book.txt model-review.json locators.json --review-sha256 REVIEW_SHA256 --inspect

The locator audit contains only both SHA-256 digests, suggestion IDs, nonblank
paragraph ordinals, one-based physical line numbers, and zero-based half-open
UTF-8 byte intervals from the original file. The byte intervals include any
initial BOM and preceding CRLF bytes; they are not normalized text offsets.
Neither the original nor the replacement literals are copied into the audit.
The pinned model-review JSON itself may contain manuscript text and should
remain local. Its digest pins the supplied JSON, not its author, model weights,
license, inference origin, or the correctness of a suggestion.

Both inspection and proposal refuse protected rows rather than offering an edit
to a code/math block, exact inline literal, chapter heading, recognized quote or
dialogue, source URL, or explicit citation/attribution. Use direct author
review on those rows. An ordinary accepted locator is not permission to edit.
The same manual selection, separate preview and approval still apply.

## Optional Chinese spelling-review engines: not enabled

| Candidate | Upstream evidence | AutoBookForge readiness |
|---|---|---|
| pycorrector with a KenLM n-gram scorer | [pycorrector code license](https://github.com/shibing624/pycorrector/blob/master/LICENSE) is Apache-2.0; [v1.1.4 release notes](https://github.com/shibing624/pycorrector/releases) include KenLM batch support examples and proper-name fixes. The [KenLM upstream library](https://github.com/kpu/kenlm/blob/master/LICENSE) is mainly LGPL-2.1-or-later with file-level exceptions. The [published Chinese KenLM model card](https://huggingface.co/shibing624/chinese-kenlm-klm) separately declares BigScience BLOOM RAIL 1.0. | Lower-complexity scorer option, but code, checkpoint and corpus terms must be reviewed separately; not a redistributable bundle decision. |
| pycorrector MacBERT4CSC | [Checkpoint card](https://huggingface.co/shibing624/macbert4csc-base-chinese) declares Apache-2.0 and lists ONNX and Safetensors variants. The card reports spelling-benchmark results, not publishing-domain validation. | First candidate to measure for short Chinese substitution suggestions once a budget is approved. No tokenizer/runtime integration, quality benchmark, or weights verified here. |
| PaddleNLP ERNIE-CSC | [PaddleNLP code license](https://github.com/PaddlePaddle/PaddleNLP/blob/develop/LICENSE) is Apache-2.0; [Taskflow docs](https://paddlenlp.readthedocs.io/en/latest/model_zoo/taskflow.html) describe phonetic correction and ONNX support. [Project releases](https://github.com/PaddlePaddle/PaddleNLP/releases) show maintained platform releases, not necessarily checkpoint refreshes. | An alternative comparator; the specific checkpoint's distribution conditions and local runtime footprint remain unverified. |

Native Rust L3 currently defines an injectable model trait and a no-op
implementation. It does not load ONNX or Candle weights. This bridge only
reads an explicitly selected bounded JSON file; it never downloads weight files,
loads executable model artifacts, runs an inference provider, or modifies text
by itself. Before enabling a local backend, measure peak memory, storage and
false changes on an authorized test corpus with names, dialogue, traditional
characters and verbatim excerpts. Keep non-model proofreading usable by default.
