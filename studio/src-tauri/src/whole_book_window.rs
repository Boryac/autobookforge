//! Native-only attended entry, including separately confirmed local Save As.
//! No commands or WebView transfer.
//! Appends to the current Windows system menu without creating a menu bar.

use crate::whole_book_bundle::{
    pick_whole_book_bundle,
    save::{pick_save_target, SaveError, StagedEpub},
};
use abf_studio_core::whole_book_preview::{WholeBookPreviewReview, WholeBookPreviewSession};
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{Arc, Condvar, Mutex, OnceLock, Weak},
    time::{Duration, Instant},
};
use tauri::{
    webview::{PageLoadEvent, PageLoadPayload},
    Manager,
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                AppendMenuW, GetMenuState, GetSystemMenu, GetWindowThreadProcessId, IsWindow,
                MessageBoxW, IDOK, IDYES, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_OK, MB_OKCANCEL,
                MB_YESNO, MF_BYCOMMAND, MF_STRING, WM_CLOSE, WM_NCDESTROY, WM_SYSCOMMAND,
            },
        },
    },
};

const MENU_ID: u32 = 0xABE0;
const SUBCLASS_ID: usize = 0xABF036;
const ARTIFACT_AGE: Duration = Duration::from_secs(45);
const MAX_EPUB: usize = 64 * 1024 * 1024;
const UNAVAILABLE: &str = "无法准备此预览。未生成或保存任何文件。";
static HOST: OnceLock<Mutex<Option<Arc<Host>>>> = OnceLock::new();

struct Job {
    live: Mutex<bool>,
    wake: Condvar,
}

impl Job {
    fn new() -> Self {
        Self {
            live: Mutex::new(true),
            wake: Condvar::new(),
        }
    }
    fn current(&self) -> bool {
        self.live.lock().map(|live| *live).unwrap_or(false)
    }
    fn cancel(&self) {
        if let Ok(mut live) = self.live.lock() {
            *live = false;
            self.wake.notify_all();
        }
    }
    fn wait_through(&self, end: Instant) {
        if let Ok(live) = self.live.lock() {
            let remaining = end.saturating_duration_since(Instant::now());
            drop(self.wake.wait_timeout_while(live, remaining, |flag| *flag));
        }
    }
}

struct Artifact {
    // Retained only for this native interaction; no byte accessor or file API.
    bytes: Box<[u8]>,
    digest: String,
    expires: Instant,
}

struct SaveApproval {
    digest: String,
    destination: String,
    expires: Instant,
}

#[derive(Default)]
struct Flow {
    running: Weak<Job>,
    artifact: Option<Artifact>,
    armed_save: Option<SaveApproval>,
    save_taken: bool,
}

impl Flow {
    fn invalidate(&mut self) {
        if let Some(job) = self.running.upgrade() {
            job.cancel();
        }
        self.artifact = None;
        self.armed_save = None;
    }
    fn start(&mut self) -> Option<Arc<Job>> {
        // A new deliberate selection first revokes an unfinished earlier job.
        // No second picker while that earlier job still has a live work object.
        self.invalidate();
        if self.running.strong_count() != 0 {
            return None;
        }
        let job = Arc::new(Job::new());
        self.running = Arc::downgrade(&job);
        self.save_taken = false;
        Some(job)
    }
    fn owns(&self, job: &Arc<Job>) -> bool {
        self.running.ptr_eq(&Arc::downgrade(job)) && job.current()
    }
    fn retain(
        &mut self,
        job: &Arc<Job>,
        bytes: Vec<u8>,
        digest: &str,
        now: Instant,
    ) -> Option<Instant> {
        if !self.owns(job)
            || self.save_taken
            || self.artifact.is_some()
            || bytes.is_empty()
            || bytes.len() > MAX_EPUB
            || short_digest(digest).is_none()
        {
            return None;
        }
        let expires = now.checked_add(ARTIFACT_AGE)?;
        self.artifact = Some(Artifact {
            bytes: bytes.into_boxed_slice(),
            digest: digest.to_owned(),
            expires,
        });
        Some(expires)
    }

    fn take_for_save(
        &mut self,
        job: &Arc<Job>,
        digest: &str,
        destination: &str,
        now: Instant,
    ) -> Option<Artifact> {
        if !self.owns(job)
            || self.save_taken
            || self.armed_save.is_some()
            || self
                .artifact
                .as_ref()
                .is_none_or(|a| a.digest != digest || now >= a.expires)
        {
            return None;
        }
        let artifact = self.artifact.take()?;
        self.save_taken = true;
        self.armed_save = Some(SaveApproval {
            digest: artifact.digest.clone(),
            destination: destination.to_owned(),
            expires: artifact.expires,
        });
        Some(artifact)
    }

    fn claim_save_commit(
        &mut self,
        job: &Arc<Job>,
        digest: &str,
        destination: &str,
        now: Instant,
    ) -> bool {
        if !self.owns(job) {
            return false;
        }
        self.armed_save.take().is_some_and(|approval| {
            approval.digest == digest
                && approval.destination == destination
                && now < approval.expires
        })
    }
    fn discard_for(&mut self, job: &Arc<Job>) {
        if self.running.ptr_eq(&Arc::downgrade(job)) {
            self.artifact = None;
            self.armed_save = None;
            job.cancel();
        }
    }
    fn expire(&mut self, job: &Arc<Job>, now: Instant) {
        if self
            .artifact
            .as_ref()
            .is_some_and(|artifact| now >= artifact.expires)
            || self
                .armed_save
                .as_ref()
                .is_some_and(|approval| now >= approval.expires)
        {
            self.discard_for(job);
        }
    }
}

struct Host {
    window: tauri::WebviewWindow,
    hwnd_value: usize,
    flow: Mutex<Flow>,
}
impl Host {
    fn owner(&self) -> Option<HWND> {
        let hwnd = self.window.hwnd().ok()?;
        if hwnd.0 as usize != self.hwnd_value
            || !unsafe { IsWindow(Some(hwnd)) }.as_bool()
            || unsafe { GetWindowThreadProcessId(hwnd, None) } != unsafe { GetCurrentThreadId() }
        {
            return None;
        }
        // Accept only the application's embedded Windows WebView origin.
        // No developer origin, localhost app route, custom override or renderer payload.
        let url = self.window.url().ok()?;
        if tauri::is_dev()
            || !matches!(url.scheme(), "http" | "https")
            || url.host_str() != Some("tauri.localhost")
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        Some(hwnd)
    }
    fn current_owner(&self, job: &Arc<Job>) -> Option<HWND> {
        if !self.flow.lock().ok()?.owns(job) {
            return None;
        }
        self.owner().filter(|_| job.current())
    }
    fn discard(&self, job: &Arc<Job>) {
        if let Ok(mut flow) = self.flow.lock() {
            flow.discard_for(job);
        }
    }
}

fn host_slot() -> &'static Mutex<Option<Arc<Host>>> {
    HOST.get_or_init(|| Mutex::new(None))
}

fn host_for(hwnd: HWND) -> Option<Arc<Host>> {
    host_slot()
        .lock()
        .ok()?
        .as_ref()
        .filter(|host| host.hwnd_value == hwnd.0 as usize)
        .cloned()
}

pub(crate) fn install(app: &tauri::App) {
    if tauri::is_dev() {
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    if host_slot()
        .lock()
        .map(|slot| slot.is_some())
        .unwrap_or(true)
        || !unsafe { IsWindow(Some(hwnd)) }.as_bool()
        || unsafe { GetWindowThreadProcessId(hwnd, None) } != unsafe { GetCurrentThreadId() }
    {
        return;
    }
    // Do not replace, reset, redraw, or create an application menu bar.
    // Install message handling before appending the one library-owned item.
    unsafe {
        let menu = GetSystemMenu(hwnd, false);
        if menu.0.is_null() || GetMenuState(menu, MENU_ID, MF_BYCOMMAND) != u32::MAX {
            return;
        }
        if !SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0).as_bool() {
            return;
        }
        if AppendMenuW(menu, MF_STRING, MENU_ID as usize, w!("审阅整书预览包…")).is_err() {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
            return;
        }
    }
    if let Ok(mut slot) = host_slot().lock() {
        *slot = Some(Arc::new(Host {
            window,
            hwnd_value: hwnd.0 as usize,
            flow: Mutex::new(Flow::default()),
        }));
    }
}

pub(crate) fn page_load(webview: &tauri::Webview, payload: &PageLoadPayload<'_>) {
    if webview.label() != "main" || !matches!(payload.event(), PageLoadEvent::Started) {
        return;
    }
    // No cross-thread HWND lookup inside the navigation callback. A late
    // navigation notice can only revoke, never authorize a native job.
    let host = host_slot().lock().ok().and_then(|slot| slot.clone());
    if let Some(host) = host {
        if let Ok(mut flow) = host.flow.lock() {
            flow.invalidate();
        }
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _subclass_id: usize,
    _data: usize,
) -> LRESULT {
    let handled = catch_unwind(AssertUnwindSafe(|| native_event(hwnd, msg, wp)));
    if matches!(handled, Ok(true)) {
        return LRESULT(0);
    }
    if handled.is_err() {
        if let Some(host) = host_for(hwnd) {
            if let Ok(mut flow) = host.flow.lock() {
                flow.invalidate();
            }
        }
    }
    // Keep ordinary system commands and lifetime messages on the original chain.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

fn native_event(hwnd: HWND, msg: u32, wp: WPARAM) -> bool {
    let selection = msg == WM_SYSCOMMAND && (wp.0 & 0xFFF0) == MENU_ID as usize;
    if !selection && !matches!(msg, WM_CLOSE | WM_NCDESTROY) {
        return false;
    }
    let Some(host) = host_for(hwnd) else {
        return false;
    };
    if matches!(msg, WM_CLOSE | WM_NCDESTROY) {
        if let Ok(mut flow) = host.flow.lock() {
            flow.invalidate();
        }
        if msg == WM_NCDESTROY {
            if let Ok(mut slot) = host_slot().lock() {
                if slot
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &host))
                {
                    *slot = None;
                }
            }
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID) };
        }
        return false;
    }
    if !selection || host.owner() != Some(hwnd) {
        return false;
    }
    let job = host.flow.lock().ok().and_then(|mut flow| flow.start());
    if let Some(job) = job {
        // Tauri's main-thread dispatcher executes inline on the UI thread.
        // Queue from outside the subclass stack before any modal operation.
        let dispatch = host.window.app_handle().clone();
        let work = host.clone();
        let _ = std::thread::Builder::new()
            .name("abf-native-preview-dispatch".into())
            .spawn(move || {
                let _ = dispatch.run_on_main_thread(move || select_bundle(work, job));
            });
    }
    true
}

fn info(hwnd: HWND, text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let _ = unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(text.as_ptr()),
            w!("整书本地预览"),
            MB_OK | MB_ICONINFORMATION,
        )
    };
}

fn fail(host: &Host, job: &Arc<Job>, message: &str) {
    if let Some(hwnd) = host.current_owner(job) {
        info(hwnd, message);
    }
    host.discard(job);
}

fn select_bundle(host: Arc<Host>, job: Arc<Job>) {
    if host.current_owner(&job).is_none() {
        return;
    }
    let bundle = match pick_whole_book_bundle(&host.window) {
        Ok(Some(bundle)) if host.current_owner(&job).is_some() => bundle,
        Ok(_) => {
            host.discard(&job);
            return;
        }
        Err(error) => {
            fail(&host, &job, &error.to_string());
            return;
        }
    };
    let worker_host = host.clone();
    let worker_job = job.clone();
    if std::thread::Builder::new()
        .name("abf-native-preview-plan".into())
        .spawn(move || {
            if !worker_job.current() {
                return;
            }
            let result = (|| {
                let snapshot = bundle.capture().map_err(|error| error.to_string())?;
                let mut session = WholeBookPreviewSession::default();
                let review = session.plan(snapshot).map_err(|_| UNAVAILABLE.to_owned())?;
                Ok::<_, String>((session, review))
            })();
            if !worker_job.current() {
                return;
            }
            let dispatch = worker_host.window.app_handle().clone();
            let _ = dispatch.run_on_main_thread(move || match result {
                Ok((session, review)) => confirm(worker_host, worker_job, session, review),
                Err(message) => fail(&worker_host, &worker_job, &message),
            });
        })
        .is_err()
    {
        fail(&host, &job, UNAVAILABLE);
    }
}

fn reviewed_profile_label(id: &str) -> Option<&'static str> {
    if !abf_export::premium_candidate_ids().contains(&id) {
        return None;
    }
    abf_layout::premium_profiles::premium_profile(id).map(|profile| profile.name_zh)
}

fn review_summary(review: &WholeBookPreviewReview) -> Option<String> {
    let plan = &review.plan;
    let receipt = short_digest(&plan.plan_blake3)?;
    let style = reviewed_profile_label(&plan.profile_id)?;
    let notes = match plan.notes {
        abf_export::WholeBookNotes::ChapterNotes => "逐章注释",
        abf_export::WholeBookNotes::BookEndnotes => "全书尾注",
    };
    let mut roles = vec![notes];
    if plan.cover_direction.is_some() {
        roles.push("离线封面");
    }
    if plan.half_title_requested {
        roles.push("简式扉页");
    }
    if review.has_moon_plum_half_title() {
        roles.push("月下梅插图（简式扉页；已核对本地素材）");
    }
    if plan.rear_rights_requested_and_supplied {
        roles.push("已提供的版权页");
    }
    if plan.classical_chapters > 0 {
        roles.push("指定的古典章式");
    }
    if plan.system_message_panels {
        roles.push("原文系统提示样式");
    }
    Some(format!("已取得本地选定文件的只读副本。\n版式：{style}；正文 {} 章；已核验素材 {} 项。\n计划：{}。\n核对码：{receipt}\n\n此步骤仅在内存中生成检查件，不打开、不保存或发布。是否继续？",
        plan.chapters, plan.assets.len(), roles.join("、")))
}

fn short_digest(digest: &str) -> Option<&str> {
    (digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit())).then(|| &digest[..12])
}

fn confirm(
    host: Arc<Host>,
    job: Arc<Job>,
    mut session: WholeBookPreviewSession,
    review: WholeBookPreviewReview,
) {
    let Some(hwnd) = host.current_owner(&job) else {
        return;
    };
    let Some(message) = review_summary(&review) else {
        fail(&host, &job, UNAVAILABLE);
        return;
    };
    let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
    let answer = unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(text.as_ptr()),
            w!("确认本地整书预览计划"),
            MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONINFORMATION,
        )
    };
    if answer != IDOK || host.current_owner(&job) != Some(hwnd) {
        host.discard(&job);
        return;
    }
    let permit = match session.begin_preview(&review.ticket, &review.plan.plan_blake3) {
        Ok(permit) => permit,
        Err(_) => {
            fail(&host, &job, "这份预览计划已过期。请重新选择并核对。");
            return;
        }
    };
    let worker_host = host.clone();
    let worker_job = job.clone();
    if std::thread::Builder::new()
        .name("abf-native-preview-render".into())
        .spawn(move || {
            if !worker_job.current() {
                return;
            }
            let rendered = permit.render();
            if !worker_job.current() {
                return;
            }
            let dispatch = worker_host.window.app_handle().clone();
            let _ = dispatch.run_on_main_thread(move || {
                if worker_host.current_owner(&worker_job).is_none() {
                    return;
                }
                let made = rendered.and_then(|candidate| session.finish_preview(candidate));
                match made {
                    Ok(proof) if !proof.publication_approved => {
                        report(worker_host, worker_job, proof.epub, &proof.epub_blake3)
                    }
                    Ok(_) | Err(_) => fail(&worker_host, &worker_job, UNAVAILABLE),
                }
            });
        })
        .is_err()
    {
        fail(&host, &job, UNAVAILABLE);
    }
}

fn report(host: Arc<Host>, job: Arc<Job>, bytes: Vec<u8>, digest: &str) {
    let Some(hwnd) = host.current_owner(&job) else {
        return;
    };
    let Some(receipt) = short_digest(digest) else {
        fail(&host, &job, UNAVAILABLE);
        return;
    };
    let size = bytes.len();
    let expires = host
        .flow
        .lock()
        .ok()
        .and_then(|mut flow| flow.retain(&job, bytes, digest, Instant::now()));
    let Some(expires) = expires else {
        fail(&host, &job, UNAVAILABLE);
        return;
    };
    let timer_host = Arc::downgrade(&host);
    let timer_job = job.clone();
    // This one wait holds no app/window-state lock. Closing the dialog, a
    // new selection, navigation or window teardown invalidates and wakes it.
    if std::thread::Builder::new()
        .name("abf-native-preview-expiry".into())
        .spawn(move || {
            timer_job.wait_through(expires);
            if let Some(host) = timer_host.upgrade() {
                if let Ok(mut flow) = host.flow.lock() {
                    flow.expire(&timer_job, Instant::now());
                }
            }
        })
        .is_err()
    {
        host.discard(&job);
        return;
    }
    if host.current_owner(&job) != Some(hwnd) {
        return;
    }
    let caption = format!("检查件已在内存生成（{size} 字节，校验码 {receipt}）。尚未保存或发布。\n\n是否为这同一份 EPUB 选择本地保存位置？取消或超时后即丢弃。");
    let prompt: Vec<u16> = caption.encode_utf16().chain([0]).collect();
    let answer = unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(prompt.as_ptr()),
            w!("保存这份本地 EPUB？"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONINFORMATION,
        )
    };
    if answer != IDYES || host.current_owner(&job) != Some(hwnd) {
        host.discard(&job);
        return;
    }
    save_as(host, job, digest);
}

fn save_as(host: Arc<Host>, job: Arc<Job>, digest: &str) {
    let Some(hwnd) = host.current_owner(&job) else {
        return;
    };
    let target = match pick_save_target(&host.window) {
        Ok(Some(target)) if host.current_owner(&job) == Some(hwnd) => target,
        Ok(_) => {
            host.discard(&job);
            return;
        }
        Err(error) => {
            fail(&host, &job, &error.to_string());
            return;
        }
    };
    let Some(receipt) = short_digest(digest) else {
        host.discard(&job);
        return;
    };
    let destination = target.label().to_owned();
    let caption = format!("将已经生成并核对的同一份 EPUB（{receipt}）保存到：\n{destination}\n\n不会重新排版，不会覆盖已有文件，也不会发布。确认保存？");
    let prompt: Vec<u16> = caption.encode_utf16().chain([0]).collect();
    let answer = unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(prompt.as_ptr()),
            w!("确认保存到选定位置"),
            MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONINFORMATION,
        )
    };
    if answer != IDOK || host.current_owner(&job) != Some(hwnd) {
        host.discard(&job);
        return;
    }

    // Move the old reviewed bytes, not a request to render a new artifact.
    let artifact = host
        .flow
        .lock()
        .ok()
        .and_then(|mut flow| flow.take_for_save(&job, digest, &destination, Instant::now()));
    let Some(artifact) = artifact else {
        host.discard(&job);
        return;
    };
    let worker_host = host.clone();
    let worker_job = job.clone();
    if std::thread::Builder::new()
        .name("abf-native-epub-save".into())
        .spawn(move || {
            if !worker_job.current() || Instant::now() >= artifact.expires {
                return;
            }
            let staged = target.stage(&artifact.bytes, &artifact.digest);
            let artifact_digest = artifact.digest;
            if !worker_job.current() {
                if let Ok(stage) = staged {
                    let _ = stage.discard();
                }
                return;
            }
            let dispatch = worker_host.window.app_handle().clone();
            let _ = dispatch.run_on_main_thread(move || match staged {
                Ok(stage) => finish_save(worker_host, worker_job, stage, &artifact_digest),
                Err(error) => fail(&worker_host, &worker_job, &error.to_string()),
            });
        })
        .is_err()
    {
        fail(&host, &job, &SaveError::Stage.to_string());
    }
}

fn finish_save(host: Arc<Host>, job: Arc<Job>, stage: StagedEpub, digest: &str) {
    let destination = stage.label().to_owned();
    let Some(hwnd) = host.current_owner(&job) else {
        let _ = stage.discard();
        return;
    };
    // Serialize just the single atomic no-replace NTFS commit with revocation.
    // Picker, prompts, BLAKE3, write and fsync all happen outside this lock.
    let outcome = host.flow.lock().ok().map(|mut flow| {
        if flow.claim_save_commit(&job, digest, &destination, Instant::now()) {
            stage.commit().map(|()| true)
        } else {
            stage.discard().map(|()| false)
        }
    });
    if host.current_owner(&job) == Some(hwnd) {
        match outcome {
            Some(Ok(true)) => info(
                hwnd,
                &format!("已保存本地 EPUB：\n{destination}\n\n未发布。"),
            ),
            Some(Ok(false)) => info(hwnd, "保存授权已过期，未创建 EPUB。"),
            Some(Err(error)) => info(hwnd, &error.to_string()),
            None => info(hwnd, &SaveError::Commit.to_string()),
        }
    }
    host.discard(&job);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_revokes_old_confirmation_and_only_one_worker_is_allowed() {
        let mut flow = Flow::default();
        let first = flow.start().unwrap();
        assert!(flow.owns(&first));
        assert!(flow.start().is_none());
        assert!(!flow.owns(&first));
        assert!(flow
            .retain(
                &first,
                b"stale simulated output".to_vec(),
                &"0".repeat(64),
                Instant::now()
            )
            .is_none());
        drop(first);
        let second = flow.start().unwrap();
        assert!(flow.owns(&second));
        flow.invalidate();
        assert!(!flow.owns(&second));
    }

    #[test]
    fn dismissal_expiry_and_an_unrelated_job_do_not_leak_an_artifact() {
        let mut flow = Flow::default();
        let job = flow.start().unwrap();
        let another = Arc::new(Job::new());
        let now = Instant::now();
        let deadline = flow
            .retain(
                &job,
                b"only a synthetic retention fixture".to_vec(),
                &"0".repeat(64),
                now,
            )
            .unwrap();
        flow.discard_for(&another);
        flow.expire(&job, now);
        assert!(flow.artifact.is_some());
        flow.expire(&job, deadline);
        assert!(flow.artifact.is_none());
        assert!(!flow.owns(&job));
    }

    #[test]
    fn captured_plan_hands_real_epub_to_the_current_native_job_only() {
        use abf_studio_core::whole_book_preview::SelectedWholeBookSnapshot;
        let source = b"# First\n\nBody contains a private sentence.\n";
        let mut session = WholeBookPreviewSession::default();
        let review = session
            .plan(SelectedWholeBookSnapshot {
                manuscript: source.to_vec().into_boxed_slice(),
                heading_policy: Default::default(),
                source: abf_export::WholeBookSource {
                    schema_version: 1,
                    manuscript_blake3: abf_ir::content_fingerprint(source),
                    title: "Private synthetic editor title".to_owned(),
                    subtitle: None,
                    language: Some("en".into()),
                    rights: None,
                },
                profile_id: "folio-quiet".into(),
                options: abf_export::WholeBookOptions::default(),
                layout: abf_layout::LayoutSettings::default(),
                cover_direction: None,
                figures: None,
                chapter_openers: None,
                paper_texture: None,
                moon_plum_half_title: None,
                classical: None,
                system_message_panels: false,
            })
            .unwrap();
        let text = review_summary(&review).unwrap();
        assert!(text.contains(short_digest(&review.plan.plan_blake3).unwrap()));
        assert!(
            !text.contains("Private synthetic editor title") && !text.contains("private sentence")
        );
        let prepared = session
            .begin_preview(&review.ticket, &review.plan.plan_blake3)
            .unwrap();
        let rendered = prepared.render().unwrap();
        let proof = session.finish_preview(rendered).unwrap();
        assert!(!proof.publication_approved && proof.epub.starts_with(b"PK"));
        let mut flow = Flow::default();
        let token = flow.start().unwrap();
        let before = proof.epub.clone();
        let digest = proof.epub_blake3.clone();
        flow.retain(&token, proof.epub, &digest, Instant::now())
            .unwrap();
        assert!(flow.artifact.as_ref().unwrap().bytes.starts_with(b"PK"));
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let scratch =
            std::env::temp_dir().join(format!("abf-verified-save-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&scratch).unwrap();
        let output = scratch.join("retained.epub");
        let stale_output = scratch.join("stale.epub");
        let destination = crate::whole_book_bundle::save::fixture_target(&output).unwrap();

        assert!(flow
            .take_for_save(&token, &"0".repeat(64), destination.label(), Instant::now())
            .is_none());
        let armed = flow
            .take_for_save(&token, &digest, destination.label(), Instant::now())
            .unwrap();
        assert!(flow
            .take_for_save(&token, &digest, destination.label(), Instant::now())
            .is_none());
        let stage = destination.stage(&armed.bytes, &armed.digest).unwrap();
        assert!(!output.exists());
        assert!(flow.claim_save_commit(&token, &digest, stage.label(), Instant::now()));
        stage.commit().unwrap();
        assert_eq!(std::fs::read(&output).unwrap(), before);
        assert_eq!(
            abf_ir::content_fingerprint(&std::fs::read(&output).unwrap()),
            digest
        );

        flow.invalidate();
        drop(token);
        let token = flow.start().unwrap();
        flow.retain(&token, before.clone(), &digest, Instant::now())
            .unwrap();
        let stale = crate::whole_book_bundle::save::fixture_target(&stale_output).unwrap();
        let arm = flow
            .take_for_save(&token, &digest, stale.label(), Instant::now())
            .unwrap();
        let stage = stale.stage(&arm.bytes, &arm.digest).unwrap();
        flow.invalidate(); // models page navigation, native close or reselection
        assert!(!flow.claim_save_commit(&token, &digest, stage.label(), Instant::now()));
        stage.discard().unwrap();
        assert!(!stale_output.exists());
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 1);
        assert_eq!(std::fs::read(&output).unwrap(), before);
        assert!(!flow.owns(&token));
        std::fs::remove_file(output).unwrap();
        std::fs::remove_dir(scratch).unwrap();
    }

    #[test]
    fn every_supported_export_profile_has_its_trusted_native_review_label() {
        for id in abf_export::premium_candidate_ids() {
            let trusted = abf_layout::premium_profiles::premium_profile(id).unwrap();
            assert_eq!(reviewed_profile_label(id), Some(trusted.name_zh));
        }
        for (id, label) in [
            ("centered-gate", "留白章页"),
            ("exercise-workbook", "习题工作册"),
            ("layered-outline", "分级论纲"),
            ("ledger-letters", "书信清单"),
        ] {
            assert_eq!(reviewed_profile_label(id), Some(label));
        }
        assert!(reviewed_profile_label("private title from author").is_none());
    }

    #[test]
    fn only_bounded_fingerprints_can_reach_native_dialog_strings() {
        assert_eq!(short_digest(&"a".repeat(64)), Some("aaaaaaaaaaaa"));
        assert_eq!(short_digest("\0private name"), None);
        assert_eq!(short_digest(&"é".repeat(32)), None);
    }
}
