//! Bounded, byte-only intake against an independently retained local review receipt.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{validate_pack, SkillPack, SkillPackManifest, SkillRegError};

pub const INTAKE_SCHEMA: &str = "autobookforge.native-skill-package-review.v1";
const MAX_RECEIPT: usize = 16 * 1024;
const MAX_MEMBER: usize = 128 * 1024;
const MAX_SOURCE: usize = 64 * 1024;
const MAX_FILES: usize = 28;
const MAX_FIXTURES: usize = 24;

pub struct IntakeMember<'a> {
    /// Inventory label only. This API never opens a path.
    pub name: &'a str,
    pub bytes: &'a [u8],
}

pub struct IntakeSource<'a> {
    pub label: &'a str,
    pub evidence: &'a [u8],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    schema: String,
    name: String,
    version: String,
    author: String,
    license: String,
    source_label: String,
    source_evidence_blake3: String,
    files: Vec<FilePin>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePin {
    name: String,
    blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntakeReview {
    pub name: String,
    pub version: String,
    pub author: String,
    pub license: String,
    pub source_label: String,
    pub source_evidence_blake3: String,
    pub files_matched: usize,
    pub fixtures_checked: usize,
    pub package_installed: bool,
    pub skill_executed: bool,
    pub rights_verified: bool,
    pub listed: bool,
}

fn hold(reason: &str) -> SkillRegError {
    SkillRegError::Invalid(format!("skill intake held: {reason}"))
}

fn plain(label: &str) -> bool {
    !label.is_empty()
        && label.chars().count() <= 200
        && label.trim() == label
        && !label.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

fn numeric_version(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.');
    let mut number = [0; 3];
    for item in &mut number {
        let part = parts.next()?;
        if part.is_empty()
            || !part.bytes().all(|byte| byte.is_ascii_digit())
            || (part != "0" && part.starts_with('0'))
        {
            return None;
        }
        *item = part.parse().ok()?;
    }
    parts.next().is_none().then_some(number)
}

fn stable_version(version: &str) -> bool {
    numeric_version(version).is_some()
}

fn pin_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_fixture(name: &str) -> bool {
    name.strip_prefix("fixtures/")
        .and_then(|name| name.strip_suffix(".json"))
        .is_some_and(|stem| {
            !stem.is_empty()
                && stem.len() <= 80
                && stem.as_bytes()[0].is_ascii_alphanumeric()
                && stem
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
        })
}

fn known(name: &str) -> bool {
    matches!(name, "pack.toml" | "SKILL.md" | "LICENSE" | "schema.json") || is_fixture(name)
}

/// Accept bytes only after they match a trusted review receipt, then use the existing
/// native package schema and output firewall. A receipt is not a signature, licence
/// opinion or execution approval. The caller must obtain it independently of the package.
pub fn review_local_intake(
    receipt_bytes: &[u8],
    source: IntakeSource<'_>,
    members: &[IntakeMember<'_>],
) -> Result<IntakeReview, SkillRegError> {
    if receipt_bytes.is_empty()
        || receipt_bytes.len() > MAX_RECEIPT
        || source.evidence.is_empty()
        || source.evidence.len() > MAX_SOURCE
        || members.len() > MAX_FILES
    {
        return Err(hold("input limit exceeded or required evidence empty"));
    }
    let receipt: Receipt = serde_json::from_slice(receipt_bytes)
        .map_err(|_| hold("invalid or ambiguous review receipt"))?;
    if receipt.schema != INTAKE_SCHEMA
        || receipt.files.len() != members.len()
        || ![
            &receipt.name,
            &receipt.author,
            &receipt.license,
            &receipt.source_label,
        ]
        .iter()
        .all(|s| plain(s))
        || !stable_version(&receipt.version)
        || !pin_hex(&receipt.source_evidence_blake3)
        || source.label != receipt.source_label
        || !std::str::from_utf8(source.evidence)
            .is_ok_and(|s| !s.trim().is_empty() && !s.contains('\0'))
        || blake3::hash(source.evidence).to_hex().as_str() != receipt.source_evidence_blake3
    {
        return Err(hold(
            "receipt identity, stable version, source or inventory disagree",
        ));
    }

    let mut pins = BTreeMap::new();
    let mut folded = BTreeSet::new();
    let mut fixtures_expected = 0;
    for pin in &receipt.files {
        if !known(&pin.name)
            || !pin_hex(&pin.blake3)
            || !folded.insert(pin.name.to_ascii_lowercase())
        {
            return Err(hold("unknown, duplicate or invalid member in receipt"));
        }
        if is_fixture(&pin.name) {
            fixtures_expected += 1;
        }
        pins.insert(pin.name.as_str(), pin.blake3.as_str());
    }
    if fixtures_expected > MAX_FIXTURES
        || !["pack.toml", "SKILL.md", "LICENSE"]
            .iter()
            .all(|key| pins.contains_key(key))
    {
        return Err(hold("missing required members or too many fixtures"));
    }

    let mut verified = BTreeMap::new();
    for member in members {
        if member.name.len() > 96 || member.bytes.is_empty() || member.bytes.len() > MAX_MEMBER {
            return Err(hold("member label or byte bounds failed"));
        }
        let pin = pins
            .remove(member.name)
            .ok_or_else(|| hold("unlisted or repeated package member"))?;
        if blake3::hash(member.bytes).to_hex().as_str() != pin {
            return Err(hold("package member bytes changed from review"));
        }
        let text = std::str::from_utf8(member.bytes)
            .map_err(|_| hold("package members must be exact UTF-8 text"))?;
        if text.contains('\0') {
            return Err(hold("package member contains a NUL byte"));
        }
        verified.insert(member.name, text);
    }
    if !pins.is_empty() {
        return Err(hold("missing reviewed package member"));
    }

    let manifest_fields: toml::Table = toml::from_str(verified.remove("pack.toml").unwrap())
        .map_err(|_| hold("invalid manifest TOML"))?;
    let known_manifest = [
        "name",
        "version",
        "domain",
        "output_schema",
        "author",
        "license",
        "description",
        "tags",
        "min_engine",
    ];
    if manifest_fields
        .keys()
        .any(|key| !known_manifest.contains(&key.as_str()))
    {
        return Err(hold("unknown package manifest metadata"));
    }
    let manifest: SkillPackManifest = toml::Value::Table(manifest_fields)
        .try_into()
        .map_err(|_| hold("invalid native manifest identity or schema"))?;
    if manifest.name != receipt.name
        || manifest.version != receipt.version
        || manifest.author != receipt.author
        || manifest.license != receipt.license
    {
        return Err(hold(
            "manifest identity differs from the independent receipt",
        ));
    }
    let body = verified.remove("SKILL.md").unwrap();
    let licence = verified.remove("LICENSE").unwrap();
    let schema = verified.remove("schema.json").map(str::to_owned);
    let fixtures = verified
        .into_iter()
        .map(|(name, text)| (name.strip_prefix("fixtures/").unwrap().into(), text.into()))
        .collect();
    let pack = SkillPack::from_parts(manifest, body, schema, fixtures, licence);
    let validation = validate_pack(&pack);
    if !validation.ok {
        return Err(hold(
            "native package validation failed (manifest, licence, schema or output firewall)",
        ));
    }
    Ok(IntakeReview {
        name: receipt.name,
        version: receipt.version,
        author: receipt.author,
        license: receipt.license,
        source_label: receipt.source_label,
        source_evidence_blake3: receipt.source_evidence_blake3,
        files_matched: members.len(),
        fixtures_checked: validation.fixtures_checked,
        package_installed: false,
        skill_executed: false,
        rights_verified: false,
        listed: false,
    })
}

/// Exact caller-selected release inputs. The retained receipt pin comes
/// independently of the release archive; this API does not open member paths.
pub struct IntakeRelease<'a> {
    pub receipt_bytes: &'a [u8],
    pub retained_receipt_blake3: &'a str,
    pub source: IntakeSource<'a>,
    pub members: &'a [IntakeMember<'a>],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntakeMemberChange {
    pub name: String,
    pub before_blake3: Option<String>,
    pub after_blake3: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntakeUpgradeReview {
    pub schema: &'static str,
    pub before_receipt_blake3: String,
    pub after_receipt_blake3: String,
    pub before: IntakeReview,
    pub after: IntakeReview,
    pub unchanged_member_count: usize,
    pub member_changes: Vec<IntakeMemberChange>,
    pub compatibility_verified: bool,
    pub upgrade_approved: bool,
}

fn verified_release(release: &IntakeRelease<'_>) -> Result<IntakeReview, SkillRegError> {
    if release.receipt_bytes.is_empty()
        || release.receipt_bytes.len() > MAX_RECEIPT
        || !pin_hex(release.retained_receipt_blake3)
        || blake3::hash(release.receipt_bytes).to_hex().as_str() != release.retained_receipt_blake3
    {
        return Err(hold(
            "release receipt bytes do not match their independently retained digest",
        ));
    }
    review_local_intake(
        release.receipt_bytes,
        IntakeSource {
            label: release.source.label,
            evidence: release.source.evidence,
        },
        release.members,
    )
}

fn inventory<'a>(members: &'a [IntakeMember<'a>]) -> BTreeMap<&'a str, &'a [u8]> {
    members
        .iter()
        .map(|member| (member.name, member.bytes))
        .collect()
}

/// Compare two separately reviewed immutable inputs after the native schema and
/// output firewall. Nothing is registered, installed, executed, or approved.
pub fn review_local_upgrade(
    before: IntakeRelease<'_>,
    after: IntakeRelease<'_>,
) -> Result<IntakeUpgradeReview, SkillRegError> {
    let reviewed_before = verified_release(&before)?;
    let reviewed_after = verified_release(&after)?;
    if reviewed_before.name != reviewed_after.name
        || reviewed_before.author != reviewed_after.author
        || reviewed_before.source_label != reviewed_after.source_label
        || reviewed_before.license != reviewed_after.license
    {
        return Err(hold(
            "release provenance or license declarations differ; separate review is required",
        ));
    }
    let old_version = numeric_version(&reviewed_before.version)
        .ok_or_else(|| hold("invalid baseline version"))?;
    let new_version = numeric_version(&reviewed_after.version)
        .ok_or_else(|| hold("invalid candidate version"))?;
    if new_version <= old_version {
        return Err(hold("candidate must have a strictly newer stable version"));
    }

    let old = inventory(before.members);
    let new = inventory(after.members);
    if old.get("LICENSE") != new.get("LICENSE") {
        return Err(hold(
            "release license bytes differ; separate review is required",
        ));
    }
    let names: BTreeSet<_> = old.keys().copied().chain(new.keys().copied()).collect();
    let mut unchanged_member_count = 0;
    let mut member_changes = Vec::new();
    for name in names {
        let left = old.get(name);
        let right = new.get(name);
        if left == right {
            unchanged_member_count += 1;
        } else {
            member_changes.push(IntakeMemberChange {
                name: name.into(),
                before_blake3: left.map(|bytes| blake3::hash(bytes).to_hex().to_string()),
                after_blake3: right.map(|bytes| blake3::hash(bytes).to_hex().to_string()),
            });
        }
    }
    Ok(IntakeUpgradeReview {
        schema: "autobookforge.native-skill-package-upgrade-review.v1",
        before_receipt_blake3: before.retained_receipt_blake3.into(),
        after_receipt_blake3: after.retained_receipt_blake3.into(),
        before: reviewed_before,
        after: reviewed_after,
        unchanged_member_count,
        member_changes,
        compatibility_verified: false,
        upgrade_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PACK: &[u8] = include_bytes!("../../../skills/examples/art-direction-plus/pack.toml");
    const SKILL: &[u8] = include_bytes!("../../../skills/examples/art-direction-plus/SKILL.md");
    const LICENCE: &[u8] = include_bytes!("../../../skills/examples/art-direction-plus/LICENSE");
    const FIXTURE: &[u8] =
        include_bytes!("../../../skills/examples/art-direction-plus/fixtures/ok.json");
    const SOURCE: &[u8] = b"This test reviewed the in-repository art-direction-plus example.";
    const SOURCE_LABEL: &str = "Tracked AutoBookForge example reviewed locally";

    fn package<'a>(fixture: &'a [u8]) -> [IntakeMember<'a>; 4] {
        [
            IntakeMember {
                name: "pack.toml",
                bytes: PACK,
            },
            IntakeMember {
                name: "SKILL.md",
                bytes: SKILL,
            },
            IntakeMember {
                name: "LICENSE",
                bytes: LICENCE,
            },
            IntakeMember {
                name: "fixtures/ok.json",
                bytes: fixture,
            },
        ]
    }

    fn source() -> IntakeSource<'static> {
        IntakeSource {
            label: SOURCE_LABEL,
            evidence: SOURCE,
        }
    }

    fn receipt(members: &[IntakeMember<'_>]) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "schema": INTAKE_SCHEMA,
            "name": "art-direction-plus",
            "version": "1.0.0",
            "author": "community",
            "license": "MIT",
            "source_label": SOURCE_LABEL,
            "source_evidence_blake3": blake3::hash(SOURCE).to_hex().as_str(),
            "files": members.iter().map(|m| json!({
                "name": m.name, "blake3": blake3::hash(m.bytes).to_hex().as_str()
            })).collect::<Vec<_>>()
        }))
        .unwrap()
    }

    #[test]
    fn compares_two_real_releases_only_after_independently_pinned_intakes() {
        assert!(numeric_version("1.10.0").unwrap() > numeric_version("1.9.0").unwrap());
        let old = package(FIXTURE);
        let old_receipt = receipt(&old);
        let old_pin = blake3::hash(&old_receipt).to_hex();
        let changed_manifest = std::str::from_utf8(PACK)
            .unwrap()
            .replace("1.0.0", "1.10.0");
        let new_source = b"Independent maintainer release evidence for edition 1.10.0";
        let new_evidence_pin = blake3::hash(new_source).to_hex();
        let mut new = package(FIXTURE);
        new[0].bytes = changed_manifest.as_bytes();
        new[3].name = "fixtures/revised.json";
        let new_receipt = |members: &[IntakeMember<'_>]| {
            let mut data: serde_json::Value = serde_json::from_slice(&receipt(members)).unwrap();
            data["version"] = json!("1.10.0");
            data["source_evidence_blake3"] = json!(new_evidence_pin.as_str());
            serde_json::to_vec(&data).unwrap()
        };
        let old_input = || IntakeRelease {
            receipt_bytes: &old_receipt,
            retained_receipt_blake3: old_pin.as_str(),
            source: source(),
            members: &old,
        };
        let run = |members: &[IntakeMember<'_>], reviewed: &[u8], pin: &str| {
            review_local_upgrade(
                old_input(),
                IntakeRelease {
                    receipt_bytes: reviewed,
                    retained_receipt_blake3: pin,
                    source: IntakeSource {
                        label: SOURCE_LABEL,
                        evidence: new_source,
                    },
                    members,
                },
            )
        };
        let reviewed = new_receipt(&new);
        let reviewed_pin = blake3::hash(&reviewed).to_hex();
        let result = run(&new, &reviewed, reviewed_pin.as_str()).unwrap();
        assert_eq!(
            (
                result.before.version.as_str(),
                result.after.version.as_str()
            ),
            ("1.0.0", "1.10.0")
        );
        let summary = &result.member_changes;
        assert_eq!(
            summary
                .iter()
                .map(|x| (
                    x.name.as_str(),
                    x.before_blake3.is_some(),
                    x.after_blake3.is_some()
                ))
                .collect::<Vec<_>>(),
            [
                ("fixtures/ok.json", true, false),
                ("fixtures/revised.json", false, true),
                ("pack.toml", true, true)
            ]
        );
        assert_eq!(result.unchanged_member_count, 2);
        assert!(!result.compatibility_verified && !result.upgrade_approved);
        assert!(
            !result.after.package_installed && !result.after.listed && !result.after.skill_executed
        );
        assert!(!serde_json::to_string(&result)
            .unwrap()
            .contains("Independent maintainer release evidence"));
        assert!(run(&new, &reviewed, old_pin.as_str()).is_err());
        assert!(review_local_upgrade(old_input(), old_input()).is_err());
        let mut changed_receipt = reviewed.clone();
        changed_receipt.push(b' ');
        assert!(run(&new, &changed_receipt, reviewed_pin.as_str()).is_err());

        new[2].bytes = b"MIT license, but not the same legal terms.";
        let changed_license = new_receipt(&new);
        assert!(run(
            &new,
            &changed_license,
            blake3::hash(&changed_license).to_hex().as_str()
        )
        .is_err());
        new[2].bytes = LICENCE;
        new[3].bytes = br#"{"final_text":"fails the native firewall"}"#;
        let invalid = new_receipt(&new);
        assert!(run(&new, &invalid, blake3::hash(&invalid).to_hex().as_str()).is_err());
    }

    #[test]
    fn actual_package_runs_existing_schema_firewall_without_install_or_execution() {
        let mut members = package(FIXTURE);
        let independent = receipt(&members);
        members.reverse();
        let review = review_local_intake(&independent, source(), &members).unwrap();
        assert_eq!(
            (
                review.name.as_str(),
                review.version.as_str(),
                review.license.as_str()
            ),
            ("art-direction-plus", "1.0.0", "MIT")
        );
        assert_eq!((review.files_matched, review.fixtures_checked), (4, 1));
        assert!(
            !review.skill_executed
                && !review.package_installed
                && !review.rights_verified
                && !review.listed
        );
    }

    #[test]
    fn rejects_changed_evidence_manifest_license_and_inventory() {
        let mut members = package(FIXTURE);
        let independent = receipt(&members);
        let changed_source = IntakeSource {
            evidence: b"Changed local provenance note.",
            ..source()
        };
        assert!(review_local_intake(&independent, changed_source, &members).is_err());
        let changed_manifest = [PACK, b"\n# change only raw bytes"].concat();
        members[0].bytes = &changed_manifest;
        assert!(review_local_intake(&independent, source(), &members).is_err());
        members[0].bytes = PACK;
        members[2].bytes = b"Same label, changed actual license text.";
        assert!(review_local_intake(&independent, source(), &members).is_err());
        assert!(review_local_intake(&independent, source(), &members[..3]).is_err());
    }

    #[test]
    fn rejects_unknown_duplicate_aliases_and_oversize_even_if_listed() {
        let mut members = Vec::from(package(FIXTURE));
        for label in [
            "install.exe",
            "fixtures/../ok.json",
            "fixtures/OK.json",
            "pack.toml",
        ] {
            members.push(IntakeMember {
                name: label,
                bytes: b"cannot be interpreted or installed",
            });
            assert!(
                review_local_intake(&receipt(&members), source(), &members).is_err(),
                "{label}"
            );
            members.pop();
        }
        let oversize = vec![b'x'; MAX_MEMBER + 1];
        members[3].bytes = &oversize;
        assert!(review_local_intake(&receipt(&members), source(), &members).is_err());
        let bad = String::from_utf8(receipt(&package(FIXTURE)))
            .unwrap()
            .replacen('{', r#"{"license":"MIT","#, 1);
        assert!(review_local_intake(bad.as_bytes(), source(), &package(FIXTURE)).is_err());
    }

    #[test]
    fn valid_byte_pins_do_not_bypass_native_output_validation_or_identity_rules() {
        let bad = package(br#"{"final_text":"must not be accepted"}"#);
        let issue = review_local_intake(&receipt(&bad), source(), &bad)
            .unwrap_err()
            .to_string();
        assert!(issue.contains("native package validation failed"));
        let good = package(FIXTURE);
        let nonstable = String::from_utf8(receipt(&good))
            .unwrap()
            .replace("1.0.0", "1.0.0-rc1");
        assert!(review_local_intake(nonstable.as_bytes(), source(), &good).is_err());
        let wrong_identity = String::from_utf8(receipt(&good))
            .unwrap()
            .replace("MIT", "Apache-2.0");
        assert!(review_local_intake(wrong_identity.as_bytes(), source(), &good).is_err());
        let amended_manifest = [PACK, b"\ninstall_script = \"hold.txt\"\n"].concat();
        let mut amended = good;
        amended[0].bytes = &amended_manifest;
        let issue = review_local_intake(&receipt(&amended), source(), &amended)
            .unwrap_err()
            .to_string();
        assert!(issue.contains("unknown package manifest metadata"));
    }
}
