//! Studio entry for one explicitly confirmed local category starter.
use abf_pipeline::batch_release::{
    open_exact_workspace_starter, prepare_workspace_starter, WorkspaceStarterPlan,
};
use abf_project::scaffold::{CreatedProject, StarterCategory, StarterRequest};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarterForm {
    pub slug: String,
    pub title: String,
    pub author: Option<String>,
    pub language: Option<String>,
    pub category: StarterCategory,
}

#[derive(Serialize)]
pub struct StarterPreview {
    pub confirmation_id: u32,
    pub folder: String,
    pub title: String,
    pub category: StarterCategory,
    pub template: &'static str,
}

#[derive(Serialize)]
pub struct StarterReceipt {
    pub bookfile: String,
    pub chapters: Vec<String>,
    pub open_confirmation_id: u32,
    pub registered: bool,
    pub opened_in_studio: bool,
}

struct Approval {
    id: u32,
    catalog: String,
    expires: Instant,
    plan: WorkspaceStarterPlan,
}

struct CreatedStarterApproval {
    id: u32,
    catalog: String,
    expires: Instant,
    project: CreatedProject,
}

#[derive(Default)]
struct State {
    generation: u32,
    armed: Option<Approval>,
    created: Option<CreatedStarterApproval>,
    creating: bool,
}

#[derive(Clone, Default)]
pub struct WorkspaceStarterHost(Arc<Mutex<State>>);

impl WorkspaceStarterHost {
    pub fn preview(&self, catalog: &str, form: StarterForm) -> Result<StarterPreview, String> {
        let id = {
            let mut state = self.0.lock().map_err(|_| "starter session unavailable")?;
            if state.creating {
                return Err("a starter is already being created".into());
            }
            state.armed = None;
            state.created = None;
            state.generation = state
                .generation
                .checked_add(1)
                .ok_or("starter session exhausted")?;
            state.generation
        };
        if catalog.len() > 4096 {
            return Err("invalid workspace catalog path".into());
        }
        let plan = prepare_workspace_starter(
            Path::new(catalog),
            &form.slug,
            StarterRequest {
                title: form.title,
                author: form.author,
                language: form.language,
                category: form.category,
            },
        )?;
        let mut state = self.0.lock().map_err(|_| "starter session unavailable")?;
        if state.generation != id || state.creating {
            return Err("starter selection changed; review it again".into());
        }
        let preview = StarterPreview {
            confirmation_id: id,
            folder: plan.slug().into(),
            title: plan.title().into(),
            category: plan.category(),
            template: plan.template(),
        };
        state.armed = Some(Approval {
            id,
            catalog: catalog.to_owned(),
            expires: Instant::now() + Duration::from_secs(120),
            plan,
        });
        Ok(preview)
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

    pub fn create(&self, catalog: &str, id: u32) -> Result<StarterReceipt, String> {
        let approval = {
            let mut state = self.0.lock().map_err(|_| "starter session unavailable")?;
            if state.creating
                || !state
                    .armed
                    .as_ref()
                    .is_some_and(|approval| approval.id == id)
            {
                return Err("starter confirmation is stale; review it again".into());
            }
            let approval = state.armed.take().ok_or("starter preview required")?;
            if approval.catalog != catalog || Instant::now() >= approval.expires {
                return Err("starter confirmation is stale; review it again".into());
            }
            state.creating = true;
            approval
        };
        let result = approval.plan.create(Path::new(&approval.catalog));
        let mut state = self.0.lock().map_err(|_| "starter session unavailable")?;
        state.creating = false;
        let project = result?;
        let receipt = StarterReceipt {
            bookfile: project.bookfile_path.display().to_string(),
            chapters: project
                .chapter_paths
                .iter()
                .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
                .collect(),
            open_confirmation_id: id,
            registered: false,
            opened_in_studio: false,
        };
        state.created = Some(CreatedStarterApproval {
            id,
            catalog: approval.catalog,
            expires: Instant::now() + Duration::from_secs(180),
            project,
        });
        Ok(receipt)
    }

    pub fn cancel_open(&self, id: u32) {
        if let Ok(mut state) = self.0.lock() {
            if state
                .created
                .as_ref()
                .is_some_and(|approval| approval.id == id)
            {
                state.created = None;
            }
        }
    }

    pub fn open(&self, catalog: &str, id: u32) -> Result<super::BookAst, String> {
        let approval = {
            let mut state = self.0.lock().map_err(|_| "starter session unavailable")?;
            if state.creating
                || !state
                    .created
                    .as_ref()
                    .is_some_and(|approval| approval.id == id)
            {
                return Err("the starter open confirmation is no longer available".into());
            }
            let approval = state
                .created
                .take()
                .ok_or("a newly created starter is required")?;
            if approval.catalog != catalog || Instant::now() >= approval.expires {
                return Err("the starter open confirmation is no longer available".into());
            }
            approval
        };
        let draft = open_exact_workspace_starter(&approval.project)?;
        if self
            .0
            .lock()
            .map_err(|_| "starter session unavailable")?
            .generation
            != id
        {
            return Err("the starter selection changed before opening".into());
        }
        Ok(super::book_to_ast(
            &draft,
            "starter",
            Some("UTF-8".into()),
            None,
        ))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn form(slug: &str, category: StarterCategory) -> StarterForm {
        StarterForm {
            slug: slug.into(),
            title: "An original local draft".into(),
            author: Some("Example author".into()),
            language: Some("en-GB".into()),
            category,
        }
    }

    #[test]
    fn desktop_starter_creates_six_exact_categories_without_registering_or_overwriting() {
        let root = std::env::temp_dir().join(format!(
            "abf-workspace-starter-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let catalog = root.join("Workspace.toml");
        let initial = "[[books]]\nid='peer'\nbookfile='peer-must-remain-unread/Bookfile.toml'\n";
        fs::write(&catalog, initial).unwrap();
        let path = catalog.to_str().unwrap();
        let host = WorkspaceStarterHost::default();
        assert!(host.create(path, 1).is_err());
        assert!(host
            .preview(path, form("../escape", StarterCategory::Novel))
            .is_err());
        assert!(host
            .preview(path, form("con", StarterCategory::Novel))
            .is_err());

        let edited_catalog = host
            .preview(path, form("recheck", StarterCategory::Novel))
            .unwrap();
        fs::write(&catalog, format!("{initial}\n# external edit\n")).unwrap();
        assert!(host.create(path, edited_catalog.confirmation_id).is_err());
        assert!(!root.join("recheck").exists());
        fs::write(&catalog, initial).unwrap();
        assert!(host.create(path, edited_catalog.confirmation_id).is_err());

        let racing = host
            .preview(path, form("another-owner", StarterCategory::Novel))
            .unwrap();
        let competing_dir = root.join("another-owner");
        fs::create_dir(&competing_dir).unwrap();
        fs::write(competing_dir.join("retain"), b"owned by another writer").unwrap();
        assert!(host.create(path, racing.confirmation_id).is_err());
        assert_eq!(
            fs::read(competing_dir.join("retain")).unwrap(),
            b"owned by another writer"
        );
        assert!(!competing_dir.join("Bookfile.toml").exists());

        let cancelled = host
            .preview(path, form("cancelled", StarterCategory::Novel))
            .unwrap();
        host.cancel(cancelled.confirmation_id);
        assert!(host.create(path, cancelled.confirmation_id).is_err());
        assert!(!root.join("cancelled").exists());

        for (index, category) in StarterCategory::ALL.into_iter().enumerate() {
            let slug = format!("fresh-{index}");
            let prepared = host.preview(path, form(&slug, category)).unwrap();
            assert!(!root.join(&slug).exists());
            assert_eq!(prepared.template, category.template());
            let done = host.create(path, prepared.confirmation_id).unwrap();
            assert_eq!(done.chapters.len(), 2);
            assert!(!done.registered && !done.opened_in_studio);
            assert_eq!(
                Path::new(&done.bookfile).canonicalize().unwrap(),
                root.join(&slug)
                    .join("Bookfile.toml")
                    .canonicalize()
                    .unwrap()
            );
            let bookfile = abf_project::Bookfile::load(&done.bookfile).unwrap();
            assert_eq!(
                bookfile.style.template.as_deref(),
                Some(category.template())
            );
            assert_eq!(bookfile.book.language.as_deref(), Some("en-GB"));
            assert!(root
                .join(&slug)
                .join("assets")
                .read_dir()
                .unwrap()
                .next()
                .is_none());
            assert!(!root.join(&slug).join("output").exists());
            for name in done.chapters {
                assert!(
                    fs::read_to_string(root.join(&slug).join("manuscript").join(name))
                        .unwrap()
                        .starts_with("# ")
                );
            }
            let draft = host.open(path, done.open_confirmation_id).unwrap();
            assert_eq!(draft.title, "An original local draft");
            assert_eq!(draft.source_kind, "starter");
            assert_eq!(draft.chapters.len(), 2);
            assert_eq!(draft.author.as_deref(), Some("Example author"));
            assert!(host.open(path, done.open_confirmation_id).is_err());
            assert!(host.create(path, prepared.confirmation_id).is_err());
        }
        let create_fresh = |slug| {
            let prepared = host
                .preview(path, form(slug, StarterCategory::Novel))
                .unwrap();
            host.create(path, prepared.confirmation_id).unwrap()
        };
        let modified = create_fresh("changed-chapter");
        let changed = root
            .join("changed-chapter/manuscript")
            .join(&modified.chapters[0]);
        let original = fs::read(&changed).unwrap();
        fs::write(
            &changed,
            b"# Changed source\n\nNever import this edit implicitly.\n",
        )
        .unwrap();
        assert!(host.open(path, modified.open_confirmation_id).is_err());
        assert_eq!(
            fs::read_to_string(&changed).unwrap(),
            "# Changed source\n\nNever import this edit implicitly.\n"
        );
        fs::write(&changed, original).unwrap();
        assert!(host.open(path, modified.open_confirmation_id).is_err());

        let altered = create_fresh("changed-manifest");
        let altered_before = fs::read_to_string(&altered.bookfile).unwrap();
        let declared = format!("manuscript/{}", altered.chapters[0]);
        let counterfeit =
            altered_before.replace(&declared, "../peer-must-remain-unread/chapter.md");
        assert_ne!(counterfeit, altered_before);
        fs::write(&altered.bookfile, &counterfeit).unwrap();
        assert!(host.open(path, altered.open_confirmation_id).is_err());
        assert_eq!(fs::read_to_string(&altered.bookfile).unwrap(), counterfeit);

        let cancelled_open = create_fresh("cancel-open");
        host.cancel_open(cancelled_open.open_confirmation_id);
        assert!(host
            .open(path, cancelled_open.open_confirmation_id)
            .is_err());
        let expired = create_fresh("expire-open");
        host.0.lock().unwrap().created.as_mut().unwrap().expires = Instant::now();
        assert!(host.open(path, expired.open_confirmation_id).is_err());
        assert_eq!(fs::read_to_string(catalog).unwrap(), initial);
        assert!(!root.join("peer-must-remain-unread").exists());
    }
}
