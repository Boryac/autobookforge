//! Local-only Shelf EPUB proof following one exact reviewed saved member.
use abf_pipeline::batch_release::{
    inspect_workspace_saved_book_for_proof, WorkspaceEpubProofObservation, WorkspaceEpubProofPlan,
    WorkspaceSavedBookCheck,
};
pub use abf_pipeline::batch_release::{WorkspaceProofComparison, WorkspaceProofVerification};
use serde::Serialize;
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(120);

#[derive(Debug, Serialize)]
pub struct ShelfEpubProofReceipt {
    pub member_id: String,
    pub epub: String,
    pub receipt_blake3: String,
    pub verification_id: u32,
    pub previous_verification_id: Option<u32>,
    pub publication_approved: bool,
}

#[derive(Serialize)]
pub struct ShelfSavedReview {
    #[serde(flatten)]
    pub check: WorkspaceSavedBookCheck,
    pub proof_confirmation_id: Option<u32>,
}

struct Approval {
    id: u32,
    catalog: String,
    member: String,
    expires: Instant,
    plan: WorkspaceEpubProofPlan,
}

#[derive(Clone)]
struct BuiltProof {
    id: u32,
    catalog: String,
    member: String,
    exact: WorkspaceEpubProofObservation,
}

#[derive(Default)]
struct State {
    generation: u32,
    armed: Option<Approval>,
    completed: Option<BuiltProof>,
    previous: Option<BuiltProof>,
    rendering: bool,
}

#[derive(Clone, Default)]
pub struct ShelfProofHost(Arc<Mutex<State>>);

impl ShelfProofHost {
    pub fn preview(&self, catalog: &str, member: &str) -> Result<ShelfSavedReview, String> {
        let id = {
            let mut state = self
                .0
                .lock()
                .map_err(|_| "saved book proof session unavailable")?;
            if state.rendering {
                return Err("a saved book proof is already building".into());
            }
            state.armed = None;
            if !state
                .completed
                .as_ref()
                .is_some_and(|proof| proof.catalog == catalog && proof.member == member)
            {
                state.completed = None;
                state.previous = None;
            }
            state.generation = state
                .generation
                .checked_add(1)
                .ok_or("saved book proof session exhausted")?;
            state.generation
        };
        let path = Path::new(catalog);
        if catalog.len() > 4096
            || !path.is_absolute()
            || path
                .file_name()
                .and_then(|name| name.to_str())
                .is_none_or(|leaf| !leaf.eq_ignore_ascii_case("Workspace.toml"))
        {
            return Err("Choose an absolute path to a local Workspace.toml.".into());
        }
        let (check, plan) = inspect_workspace_saved_book_for_proof(path, member)
            .map_err(|error| error.to_string())?;
        let mut state = self
            .0
            .lock()
            .map_err(|_| "saved book proof session unavailable")?;
        if state.generation != id || state.rendering {
            return Err("the saved book selection changed; check it again".into());
        }
        state.armed = plan.map(|plan| Approval {
            id,
            catalog: catalog.into(),
            member: check.member_id.clone(),
            expires: Instant::now() + TTL,
            plan,
        });
        Ok(ShelfSavedReview {
            check,
            proof_confirmation_id: state.armed.as_ref().map(|approval| approval.id),
        })
    }

    pub fn cancel(&self, id: u32) {
        if let Ok(mut state) = self.0.lock() {
            if state
                .armed
                .as_ref()
                .is_some_and(|approval| approval.id == id)
            {
                state.armed = None;
            }
        }
    }

    pub fn build(
        &self,
        catalog: &str,
        member: &str,
        id: u32,
    ) -> Result<ShelfEpubProofReceipt, String> {
        let approval = {
            let mut state = self
                .0
                .lock()
                .map_err(|_| "saved book proof session unavailable")?;
            if state.rendering
                || !state
                    .armed
                    .as_ref()
                    .is_some_and(|approval| approval.id == id)
            {
                return Err(
                    "saved book approval is stale; check the selected saved book again".into(),
                );
            }
            let approval = state
                .armed
                .take()
                .ok_or("saved book proof requires a fresh approval")?;
            if approval.catalog != catalog
                || approval.member != member
                || Instant::now() >= approval.expires
            {
                return Err(
                    "saved book approval is stale; check the selected saved book again".into(),
                );
            }
            state.rendering = true;
            approval
        };
        let outcome = approval
            .plan
            .build_with_observation(Path::new(&approval.catalog), &approval.member)
            .map_err(|error| error.to_string())
            .and_then(|(completed, exact)| {
                let epub = completed
                    .report
                    .epub
                    .ok_or("verified EPUB path is missing")?;
                Ok((
                    ShelfEpubProofReceipt {
                        member_id: approval.member.clone(),
                        epub: epub.display().to_string(),
                        receipt_blake3: completed.seal.receipt_blake3,
                        verification_id: id,
                        previous_verification_id: None,
                        publication_approved: false,
                    },
                    BuiltProof {
                        id,
                        catalog: approval.catalog,
                        member: approval.member,
                        exact,
                    },
                ))
            });
        let mut state = self
            .0
            .lock()
            .map_err(|_| "saved book proof session unavailable")?;
        state.rendering = false;
        let (mut receipt, verification) = outcome?;
        state.previous = state.completed.take().filter(|previous| {
            previous.catalog == verification.catalog
                && previous.member == verification.member
                && previous.exact.same_project_as(&verification.exact)
        });
        receipt.previous_verification_id = state.previous.as_ref().map(|proof| proof.id);
        state.completed = Some(verification);
        Ok(receipt)
    }

    pub fn forget_verification(&self, id: u32) {
        if let Ok(mut state) = self.0.lock() {
            if state.completed.as_ref().is_some_and(|proof| proof.id == id) {
                state.completed = None;
                state.previous = None;
            }
        }
    }

    pub fn compare(
        &self,
        catalog: &str,
        member: &str,
        earlier_id: u32,
        later_id: u32,
    ) -> Result<WorkspaceProofComparison, String> {
        let (earlier, later) = {
            let state = self
                .0
                .lock()
                .map_err(|_| "saved book proof session unavailable")?;
            let matched = |proof: &&BuiltProof, id| {
                proof.id == id && proof.catalog == catalog && proof.member == member
            };
            let earlier = state
                .previous
                .as_ref()
                .filter(|proof| matched(proof, earlier_id));
            let later = state
                .completed
                .as_ref()
                .filter(|proof| matched(proof, later_id));
            earlier
                .zip(later)
                .map(|(earlier, later)| (earlier.clone(), later.clone()))
                .ok_or("two recent proofs from this same saved book are required")?
        };
        let comparison = earlier
            .exact
            .compare(&later.exact, &later.member)
            .map_err(|error| {
                format!("both local EPUB proofs must verify before comparison: {error}")
            })?;
        let state = self
            .0
            .lock()
            .map_err(|_| "saved book proof session unavailable")?;
        if !state
            .previous
            .as_ref()
            .is_some_and(|proof| proof.id == earlier_id)
            || !state
                .completed
                .as_ref()
                .is_some_and(|proof| proof.id == later_id)
        {
            return Err("the saved book proof selection changed before comparison finished".into());
        }
        Ok(comparison)
    }

    pub fn verify(
        &self,
        catalog: &str,
        member: &str,
        id: u32,
    ) -> Result<WorkspaceProofVerification, String> {
        let proof = self
            .0
            .lock()
            .map_err(|_| "saved book proof session unavailable")?
            .completed
            .as_ref()
            .filter(|proof| proof.id == id && proof.catalog == catalog && proof.member == member)
            .cloned()
            .ok_or("this proof no longer belongs to the selected saved book")?;
        let observed = proof
            .exact
            .verify(Path::new(&proof.catalog), &proof.member)
            .map_err(|error| {
                format!("the saved EPUB or its receipt could not be verified: {error}")
            })?;
        if !self
            .0
            .lock()
            .map_err(|_| "saved book proof session unavailable")?
            .completed
            .as_ref()
            .is_some_and(|current| current.id == id)
        {
            return Err(
                "the saved book proof selection changed before verification finished".into(),
            );
        }
        Ok(observed)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn explicit_proof_builds_only_exact_saved_member_with_current_inherited_metadata() {
        let root = std::env::temp_dir().join(format!(
            "abf-shelf-proof-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let member = root.join("one");
        fs::create_dir_all(&member).unwrap();
        let catalog = root.join("Workspace.toml");
        let selected = member.join("Bookfile.toml");
        let body = member.join("chapter.md");
        let manifest = r#"
[defaults.book]
publisher="Workspace Publisher"
[series.paper]
name="Synthetic Reader Series"
[series.paper.defaults.book]
publisher="Series Proof Press"
[series.paper.defaults.style]
template="penguin-minimal"
[[books]]
id="one"
bookfile="one/Bookfile.toml"
series="paper"
[[books]]
id="unread"
bookfile="peer-cannot-be-opened/Bookfile.toml"
series="paper"
"#;
        let config = "[book]\ntitle='Selected saved book'\nauthor='Selected author'\n[style]\ntemplate='modern-essay'\n[[chapters]]\nsource='chapter.md'\n";
        let source = "# Chapter\n\nSavedContentExclusive prose.\n";
        fs::write(&catalog, manifest).unwrap();
        fs::write(&selected, config).unwrap();
        fs::write(&body, source).unwrap();
        let catalog_arg = catalog.to_str().unwrap();
        let host = ShelfProofHost::default();

        let stale = host.preview(catalog_arg, "one").unwrap();
        assert_eq!(stale.check.template.as_deref(), Some("modern-essay"));
        let stale = stale.proof_confirmation_id.unwrap();
        fs::write(&body, "# Chapter\n\nAn unreviewed update.\n").unwrap();
        assert!(host.build(catalog_arg, "one", stale).is_err());
        assert!(!member.join("output").exists());
        fs::write(&body, source).unwrap();
        assert!(host.build(catalog_arg, "one", stale).is_err());

        let cancel = host
            .preview(catalog_arg, "one")
            .unwrap()
            .proof_confirmation_id
            .unwrap();
        host.cancel(cancel);
        assert!(host.build(catalog_arg, "one", cancel).is_err());
        let wrong_member = host
            .preview(catalog_arg, "one")
            .unwrap()
            .proof_confirmation_id
            .unwrap();
        assert!(host.build(catalog_arg, "unread", wrong_member).is_err());
        assert!(host.build(catalog_arg, "one", wrong_member).is_err());
        assert!(!member.join("output").exists());

        fs::write(&selected, format!("{config}\n[export]\nformats=['pdf']\n")).unwrap();
        assert!(host
            .preview(catalog_arg, "one")
            .unwrap()
            .proof_confirmation_id
            .is_none());
        assert!(!member.join("output").exists());
        fs::write(&selected, config).unwrap();

        let id = host
            .preview(catalog_arg, "one")
            .unwrap()
            .proof_confirmation_id
            .unwrap();
        let receipt = host.build(catalog_arg, "one", id).unwrap();
        assert_eq!(receipt.member_id, "one");
        assert!(!receipt.publication_approved);
        let epub = PathBuf::from(receipt.epub);
        let expected = member.join("output/batch-content").canonicalize().unwrap();
        assert!(epub.starts_with(expected));
        let book = abf_ingest::ingest(&epub).unwrap().book;
        assert_eq!(book.meta.publisher.as_deref(), Some("Series Proof Press"));
        assert_eq!(book.meta.author.as_deref(), Some("Selected author"));
        assert!(book
            .chapters
            .iter()
            .flat_map(|chapter| &chapter.blocks)
            .any(|block| block.text.contains("SavedContentExclusive")));
        assert!(!epub.parent().unwrap().join("INCOMPLETE").exists());
        let exact_receipt = fs::read(
            epub.parent()
                .unwrap()
                .join(abf_pipeline::batch_release::ATTEMPT_RECEIPT),
        )
        .unwrap();
        assert_eq!(
            abf_ir::content_fingerprint(&exact_receipt),
            receipt.receipt_blake3
        );
        let proof_id = receipt.verification_id;
        let observed = |host: &ShelfProofHost| {
            serde_json::to_value(host.verify(catalog_arg, "one", proof_id).unwrap()).unwrap()
        };
        let initial = observed(&host);
        let proof_bytes = fs::read(&epub).unwrap();
        assert_eq!(initial["artifact_bytes"], proof_bytes.len());
        assert_eq!(initial["artifact_intact"], true);
        assert_eq!(initial["saved_source"], "matches");
        assert_eq!(initial["publication_approved"], false);
        assert!(host.verify(catalog_arg, "unread", proof_id).is_err());
        assert!(host.verify(catalog_arg, "one", proof_id + 1).is_err());

        fs::write(&body, "# Chapter\n\nA newer saved source.\n").unwrap();
        let newer = observed(&host);
        assert_eq!(newer["artifact_intact"], true);
        assert_eq!(newer["saved_source"], "changed");
        assert_eq!(fs::read(&epub).unwrap(), proof_bytes);
        fs::remove_file(&body).unwrap();
        let missing = observed(&host);
        assert_eq!(missing["saved_source"], "unavailable");
        assert_eq!(missing["artifact_intact"], true);
        assert!(!body.exists());
        fs::write(&body, source).unwrap();

        let mut damaged = proof_bytes.clone();
        *damaged.last_mut().unwrap() ^= 1;
        fs::write(&epub, &damaged).unwrap();
        assert!(host.verify(catalog_arg, "one", proof_id).is_err());
        assert_eq!(fs::read(&epub).unwrap(), damaged);
        fs::write(&epub, &proof_bytes).unwrap();
        assert_eq!(observed(&host)["saved_source"], "matches");
        assert_eq!(
            fs::read(
                epub.parent()
                    .unwrap()
                    .join(abf_pipeline::batch_release::ATTEMPT_RECEIPT)
            )
            .unwrap(),
            exact_receipt
        );
        fs::write(&selected, config.replace("Selected author", "Later author")).unwrap();
        fs::write(
            &body,
            "# Chapter\n\nLater saved prose.\n\nA second additional paragraph.\n",
        )
        .unwrap();
        let newer = host
            .preview(catalog_arg, "one")
            .unwrap()
            .proof_confirmation_id
            .unwrap();
        let later = host.build(catalog_arg, "one", newer).unwrap();
        assert_eq!(later.previous_verification_id, Some(proof_id));
        let later_epub = PathBuf::from(later.epub);
        let later_bytes = fs::read(&later_epub).unwrap();
        // Comparison uses both reviewed runs, not the current source.
        fs::remove_file(&body).unwrap();
        let compared = host
            .compare(catalog_arg, "one", proof_id, later.verification_id)
            .unwrap();
        assert!(compared.saved_inputs_changed && compared.epub_bytes_changed);
        assert_eq!(compared.earlier.epub_bytes, proof_bytes.len() as u64);
        assert_eq!(compared.later.epub_bytes, later_bytes.len() as u64);
        assert!(compared.later.blocks > compared.earlier.blocks);
        assert_eq!(compared.changed_source_fields, ["author"]);
        assert!(!compared.publication_approved);
        assert!(!body.exists());
        assert!(host
            .compare(catalog_arg, "unread", proof_id, later.verification_id)
            .is_err());
        assert!(host
            .compare(catalog_arg, "one", later.verification_id, proof_id)
            .is_err());
        let mut corrupted = proof_bytes.clone();
        *corrupted.last_mut().unwrap() ^= 1;
        fs::write(&epub, &corrupted).unwrap();
        assert!(host
            .compare(catalog_arg, "one", proof_id, later.verification_id)
            .is_err());
        assert_eq!(fs::read(&later_epub).unwrap(), later_bytes);
        assert_eq!(fs::read(&epub).unwrap(), corrupted);
        fs::write(&epub, proof_bytes).unwrap();
        fs::write(&body, source).unwrap();
        fs::write(&selected, config).unwrap();
        host.forget_verification(later.verification_id);
        assert!(host
            .compare(catalog_arg, "one", proof_id, later.verification_id)
            .is_err());
        host.forget_verification(proof_id);
        assert!(host.verify(catalog_arg, "one", proof_id).is_err());
        assert!(host.build(catalog_arg, "one", id).is_err());
        assert!(!root.join("peer-cannot-be-opened").exists());
        assert_eq!(fs::read_to_string(catalog).unwrap(), manifest);
        assert_eq!(fs::read_to_string(selected).unwrap(), config);
        assert_eq!(fs::read_to_string(body).unwrap(), source);
    }
}
