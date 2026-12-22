# Compare two reviewed local skill releases

Use `abf_skillreg::review_local_upgrade` with two explicitly selected releases. Keep each intake receipt's BLAKE3 fingerprint separately from the package. Pass the exact receipt bytes, that retained fingerprint, the independently reviewed source evidence and immutable member bytes for each release.

The existing native intake runs independently for both releases, including the manifest, inventory, fixture schema and output firewall. Comparison then requires the same exact name, author label, source label, SPDX declaration and LICENSE bytes, with a strictly newer stable numeric version. Each release may carry different independently pinned source evidence. A changed identity or licence requires a separate review; it is not silently inherited as an upgrade.

The result reports which reviewed member bytes were changed, added or removed, with exact fingerprints and no file contents. It does not load a path, install or run a package, claim backward compatibility or licence rights, authorize an upgrade, or list a package. The numeric release ordering uses the stable version component rules from [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html); no pre-release or build metadata is supported here.
