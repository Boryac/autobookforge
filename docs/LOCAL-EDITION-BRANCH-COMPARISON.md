# Compare two local edition branches

Use the manuscript edition IDs from an existing `Lineage.toml`. Keep a trusted BLAKE3 digest of that exact declaration separately, then run the local command:

```text
abf-edition-lineage ABSOLUTE_PROJECT_DIRECTORY LINEAGE_TOML_BLAKE3 LEFT_EDITION RIGHT_EDITION
```

Pass one edition ID instead of two for the original root-to-edition verification. With two IDs, the comparison checks the exact files on both paths against their locally declared BLAKE3 pins. The file paths are not exposed in JSON. The last shared edition is `latest_common_ancestor`; `root_to_common` includes it, and `left_only` and `right_only` describe the branches in reading order from the shared edition outward. An empty branch means one tip is an ancestor of the other or both IDs are equal. An invalid declaration, unknown edition or stale manuscript withholds the entire result. A missing manuscript on an unrelated branch does not block the two selected paths and is counted as unverified. Only the declaration and selected ancestry are checked.

The common-ancestor terminology follows [Git's merge-base description](https://git-scm.com/docs/git-merge-base); this local declaration is deliberately stricter than Git's history graph because an edition has one parent and exactly one root. The tool neither runs Git nor compares prose, changes files, merges branches, restores a manuscript, authenticates authorship or authorizes publication.
