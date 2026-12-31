//! "Restore original" on the History page: which entries stand for a
//! replacement that can still be undone, the question before it, and the
//! restore itself. The only restore path is the runtime's `replace::restore`,
//! which refuses a file that changed since it was replaced.

use super::*;
use svelpix_runtime::replace::{self, Journal};
use svelpix_runtime::{JournalEntry, JournalError, OpState, WriteFailure};

/// Why a replacement cannot be undone now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Blocked {
    AlreadyRestored,
    /// A later replacement of the same file has to be undone first.
    ReplacedAgain,
    /// None was made, or it was removed or moved to the trash.
    NoBackup,
    BackupMissing,
    FileMissing,
    Changed,
}

impl Blocked {
    fn key(self) -> &'static str {
        match self {
            Self::AlreadyRestored => "history-restore-already",
            Self::ReplacedAgain => "history-restore-replaced-again",
            Self::NoBackup => "history-restore-no-backup",
            Self::BackupMissing => "history-restore-backup-missing",
            Self::FileMissing => "history-restore-file-missing",
            Self::Changed => "history-restore-changed",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    Blocked(Blocked),
    /// Another replacement holds the journal.
    Busy,
    Failed(String),
}

impl From<JournalError> for Refusal {
    fn from(error: JournalError) -> Self {
        match error {
            JournalError::Busy => Self::Busy,
            other => Self::Failed(other.to_string()),
        }
    }
}

/// The replacement one history entry stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Offer {
    id: i64,
    path: PathBuf,
    source_hash: String,
    output_hash: String,
    original_bytes: u64,
    output_bytes: u64,
    blocked: Option<Blocked>,
    /// The entry records no file name (privacy mode).
    private: bool,
}

impl Offer {
    /// The file name the row action may say; none for a private entry.
    fn row_name(&self) -> Option<String> {
        (!self.private).then(|| display_name(&self.path))
    }
}

/// The journal row `entry` stands for, or `None` when it is not a replacement
/// or cannot be told apart.
fn replacement_of<'a>(entry: &HistoryEntry, ops: &'a [JournalEntry]) -> Option<&'a JournalEntry> {
    if entry.status != "optimized" {
        return None;
    }
    let source = entry.source_hash.as_deref()?;
    let output = entry.output_hash.as_deref()?;
    let path = match (&entry.source_path, &entry.output_path) {
        // A replaced original is its own copy.
        (Some(from), Some(to)) if from == to => Some(Path::new(from)),
        (None, None) => None,
        _ => return None,
    };
    let mut same = ops.iter().filter(|op| {
        matches!(op.state, OpState::Committed | OpState::Restored)
            && op.source_hash == source
            && op.output_hash == output
            // Rows are recorded after their batch committed. A recreated
            // journal that reused an ID is newer than the row.
            && op.created_at <= entry.recorded_at
    });
    match entry.journal_id {
        // The paths of the row and the journal may be spelled differently.
        Some(id) => same.find(|op| op.id == id),
        // Older entries, and copies: only when the path and fingerprints
        // leave no doubt, so never without a path.
        None => {
            let path = path?;
            let mut same = same.filter(|op| Path::new(&op.source_path) == path);
            let found = same.next()?;
            same.next().is_none().then_some(found)
        }
    }
}

/// Why `op` cannot be undone, from the journal and file sizes; the content is
/// compared by the restore itself.
fn blocked(
    op: &JournalEntry,
    ops: &[JournalEntry],
    original_bytes: u64,
    output_bytes: u64,
) -> Option<Blocked> {
    if op.state == OpState::Restored {
        return Some(Blocked::AlreadyRestored);
    }
    if ops.iter().any(|later| {
        later.id > op.id && later.state == OpState::Committed && later.source_path == op.source_path
    }) {
        return Some(Blocked::ReplacedAgain);
    }
    let Some(backup) = &op.backup_path else {
        return Some(Blocked::NoBackup);
    };
    if !Path::new(backup).is_file() {
        return Some(Blocked::BackupMissing);
    }
    match std::fs::metadata(&op.source_path) {
        // The original's size is left to the restore: it finishes one that
        // was interrupted before the journal recorded it.
        Ok(file) if file.is_file() => {
            (file.len() != output_bytes && file.len() != original_bytes).then_some(Blocked::Changed)
        }
        _ => Some(Blocked::FileMissing),
    }
}

/// What can be restored for each of `entries`.
fn offers(journal: &Path, entries: &[HistoryEntry]) -> Result<Vec<Option<Offer>>, JournalError> {
    let nothing = || vec![None; entries.len()];
    if entries.iter().all(|e| e.status != "optimized") {
        return Ok(nothing());
    }
    let ops = replace::snapshot(journal)?;
    Ok(entries
        .iter()
        .map(|entry| {
            let op = replacement_of(entry, &ops)?;
            let output_bytes = entry.output_bytes?;
            Some(Offer {
                id: op.id,
                path: PathBuf::from(&op.source_path),
                source_hash: op.source_hash.clone(),
                output_hash: op.output_hash.clone(),
                original_bytes: entry.original_bytes,
                output_bytes,
                blocked: blocked(op, &ops, entry.original_bytes, output_bytes),
                private: entry.source_path.is_none(),
            })
        })
        .collect())
}

/// Whether `offer` can still be restored, by the entries of the journal.
fn check(ops: &[JournalEntry], offer: &Offer) -> Result<(), Refusal> {
    let op = ops
        .iter()
        .find(|op| {
            op.id == offer.id
                && Path::new(&op.source_path) == offer.path
                && op.source_hash == offer.source_hash
                && op.output_hash == offer.output_hash
        })
        .ok_or_else(|| Refusal::Failed("the replacement journal changed".into()))?;
    match blocked(op, ops, offer.original_bytes, offer.output_bytes) {
        Some(reason) => Err(Refusal::Blocked(reason)),
        None => Ok(()),
    }
}

/// What a failed restore means for the user.
fn outcome(offer: &Offer, failure: WriteFailure) -> Result<(), Refusal> {
    // The picture can be back while only the journal update failed; restoring
    // again then just records it.
    if replace::file_holds(&offer.path, &offer.source_hash) {
        log::warn!("restored, but not recorded: {}", failure.detail);
        return Ok(());
    }
    Err(match failure.reason {
        ReasonCode::SourceChanged => Refusal::Blocked(Blocked::Changed),
        _ => Refusal::Failed(failure.detail),
    })
}

fn restore_original(journal: &Path, offer: &Offer) -> Result<(), Refusal> {
    let journal = Journal::open(journal)?;
    check(&journal.list(usize::MAX)?, offer)?;
    match replace::restore(&journal, offer.id) {
        Ok(_) => Ok(()),
        Err(failure) => outcome(offer, failure),
    }
}

/// The open question and where focus returns after it.
struct Question {
    offer: Offer,
    focus: Option<FocusHandle>,
}

pub(super) struct State {
    /// By index of the shown history page.
    offers: Vec<Option<Offer>>,
    check: Option<Task<()>>,
    question: Option<Question>,
    /// A check before the question, or the restore, is running.
    busy: bool,
    /// The restore is writing; closing waits for it.
    writing: bool,
    dialog_focus: FocusHandle,
    cancel_focus: FocusHandle,
}

impl State {
    pub(super) fn new(cx: &mut Context<SvelpixApp>) -> Self {
        Self {
            offers: Vec::new(),
            check: None,
            question: None,
            busy: false,
            writing: false,
            dialog_focus: cx.focus_handle(),
            cancel_focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// Forget the shown page.
    pub(super) fn clear(&mut self) {
        self.offers.clear();
        self.check = None;
    }

    pub(super) fn close_question(&mut self) {
        self.question = None;
    }

    pub(super) fn writing(&self) -> bool {
        self.writing
    }

    pub(super) fn has_question(&self) -> bool {
        self.question.is_some()
    }

    pub(super) fn offer(&self, index: usize) -> Option<&Offer> {
        self.offers.get(index)?.as_ref()
    }

    /// Whether any shown entry has the action, so that the rows stay aligned.
    pub(super) fn any(&self) -> bool {
        self.offers.iter().any(Option::is_some)
    }
}

impl SvelpixApp {
    fn journal_path(&self) -> Option<PathBuf> {
        self.store.as_ref().map(SettingsStore::journal_path)
    }

    /// Why the action of `offer` is disabled now, as a message.
    pub(super) fn restore_blocked(&self, offer: &Offer) -> Option<SharedString> {
        if self.running.is_some() || self.watched.running() || self.history_restore.busy {
            return Some(self.t("history-restore-busy"));
        }
        offer.blocked.map(|reason| self.t(reason.key()))
    }

    /// The accessible name of the row action.
    pub(super) fn restore_label(&self, offer: &Offer) -> SharedString {
        match offer.row_name() {
            Some(name) => self.t_args("action-restore-original-for", &[("name", Arg::from(name))]),
            None => self.t("action-restore-original"),
        }
    }

    /// Match the shown entries with the journal off the UI thread.
    pub(super) fn check_history_restore(&mut self, cx: &mut Context<Self>) {
        let Some(journal) = self.journal_path() else {
            return;
        };
        let Some(Ok(page)) = &self.history_page else {
            return;
        };
        let entries = page.entries.clone();
        self.history_restore.check = Some(cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { offers(&journal, &entries) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.history_restore.offers = found.unwrap_or_else(|error| {
                    log::warn!("reading the replacement journal: {error}");
                    Vec::new()
                });
                cx.notify();
            });
        }));
    }

    fn restore_refused(&mut self, offer: &Offer, refusal: Refusal, cx: &mut Context<Self>) {
        let name = Arg::from(display_name(&offer.path));
        let reason = match refusal {
            Refusal::Blocked(reason) => self.t(reason.key()),
            Refusal::Busy => self.t("history-restore-busy"),
            Refusal::Failed(error) => error.into(),
        };
        self.notice = Some(self.t_args(
            "history-restore-failed",
            &[("name", name), ("reason", Arg::from(reason.to_string()))],
        ));
        self.check_history_restore(cx);
        cx.notify();
    }

    /// The row action: check again, then ask.
    pub(super) fn ask_history_restore(
        &mut self,
        offer: Offer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(journal) = self.journal_path() else {
            return;
        };
        if self.restore_blocked(&offer).is_some() {
            return;
        }
        let focus = window.focused(cx);
        self.history_restore.busy = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let (offer, checked) = cx
                .background_executor()
                .spawn(async move {
                    let checked = replace::snapshot(&journal)
                        .map_err(Refusal::from)
                        .and_then(|ops| check(&ops, &offer));
                    (offer, checked)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.history_restore.busy = false;
                match checked {
                    Ok(()) if this.page == Page::History => {
                        this.history_restore.cancel_focus.focus(window, cx);
                        this.history_restore.question = Some(Question { offer, focus });
                    }
                    Ok(()) => {}
                    Err(refusal) => this.restore_refused(&offer, refusal, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Esc, Cancel or the close button. Returns whether the question was open.
    pub(super) fn dismiss_history_restore(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(question) = self.history_restore.question.take() else {
            return false;
        };
        question
            .focus
            .unwrap_or_else(|| self.focus_handle.clone())
            .focus(window, cx);
        cx.notify();
        true
    }

    fn confirm_history_restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(offer) = self
            .history_restore
            .question
            .as_ref()
            .map(|q| q.offer.clone())
        else {
            return;
        };
        self.dismiss_history_restore(window, cx);
        // A batch or a watched folder may have started since the question.
        if self.running.is_some() || self.watched.running() {
            self.restore_refused(&offer, Refusal::Busy, cx);
            return;
        }
        let Some(journal) = self.journal_path() else {
            return;
        };
        self.history_restore.busy = true;
        self.history_restore.writing = true;
        cx.spawn(async move |this, cx| {
            let (offer, restored) = cx
                .background_executor()
                .spawn(async move {
                    let restored = restore_original(&journal, &offer);
                    (offer, restored)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.history_restore.busy = false;
                this.history_restore.writing = false;
                match restored {
                    Ok(()) => {
                        this.notice = Some(this.t_args(
                            "history-restore-done",
                            &[("name", Arg::from(display_name(&offer.path)))],
                        ));
                        this.check_history_restore(cx);
                        cx.notify();
                    }
                    Err(refusal) => this.restore_refused(&offer, refusal, cx),
                }
                // What waited for the restore goes on.
                this.resume_waiting_work(true, cx);
            });
        })
        .detach();
    }

    pub(super) fn render_history_restore_dialog(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let offer = self.history_restore.question.as_ref().map(|q| &q.offer);
        let (name, path) = offer.map_or_else(Default::default, |offer| {
            (display_name(&offer.path), offer.path.display().to_string())
        });
        let detail = self.t_args("history-restore-detail", &[("name", Arg::from(name))]);
        let dismiss = || {
            cx.listener(|this, _, window, cx| {
                this.dismiss_history_restore(window, cx);
            })
        };
        Self::render_alert_with_close(
            "history-restore-dialog",
            self.t("history-restore-title"),
            format!("{detail}\n{path}").into(),
            [
                Button::new("history-restore-cancel")
                    .small()
                    .outline()
                    .label(self.t("action-cancel"))
                    .track_focus(&self.history_restore.cancel_focus)
                    .on_click(dismiss()),
                Button::new("history-restore-confirm")
                    .small()
                    .danger()
                    .label(self.t("action-restore-original"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.confirm_history_restore(window, cx);
                    })),
            ],
            Some((
                &self.history_restore.dialog_focus,
                Button::new("history-restore-close")
                    .small()
                    .ghost()
                    .icon(IconName::Close)
                    .accessibility_label(self.t("action-close"))
                    .on_click(dismiss()),
            )),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use svelpix_runtime::InPlace;
    use svelpix_runtime::replace::{BACKUP_DIR_NAME, JOURNAL_FILE_NAME, replace_in_place};

    const ORIGINAL: &[u8] = b"the original picture, clearly longer than what replaced it";
    const SMALLER: &[u8] = b"the optimized picture, shorter";
    const SMALLEST: &[u8] = b"smallest";

    struct Fixture {
        dir: tempfile::TempDir,
        journal: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("tmp");
            let journal = dir.path().join("cfg").join(JOURNAL_FILE_NAME);
            Self { dir, journal }
        }

        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.dir.path().join(name);
            std::fs::write(&path, bytes).expect("write");
            path
        }

        /// Replace `path` and return the history row an older version would
        /// have recorded, without the journal ID.
        fn replace(&self, path: &Path, output: &[u8], private: bool) -> HistoryEntry {
            let original = std::fs::read(path).expect("read");
            let inp = InPlace {
                journal: Journal::open(&self.journal).expect("journal"),
                backup_dir: Some(self.journal.with_file_name(BACKUP_DIR_NAME)),
            };
            let done =
                replace_in_place(&inp, path, &original, output, || Ok(())).expect("replaced");
            let op = inp.journal.get(done.journal_id).expect("get").expect("row");
            let recorded = (!private).then(|| op.source_path.clone());
            entry(
                recorded.as_deref(),
                (&op.source_hash, &op.output_hash),
                (original.len() as u64, output.len() as u64),
                op.created_at,
            )
        }

        fn offer(&self, entry: &HistoryEntry) -> Option<Offer> {
            offers(&self.journal, std::slice::from_ref(entry))
                .expect("offers")
                .remove(0)
        }

        fn backup_of(&self, offer: &Offer) -> PathBuf {
            let journal = Journal::open(&self.journal).expect("journal");
            let op = journal.get(offer.id).expect("get").expect("row");
            PathBuf::from(op.backup_path.expect("backup"))
        }
    }

    fn entry(
        path: Option<&str>,
        (source, output): (&str, &str),
        (original_bytes, output_bytes): (u64, u64),
        recorded_at: i64,
    ) -> HistoryEntry {
        HistoryEntry {
            recorded_at,
            interface: "desktop".into(),
            profile: "balanced".into(),
            engine: String::new(),
            source_path: path.map(str::to_owned),
            output_path: path.map(str::to_owned),
            source_hash: Some(source.into()),
            output_hash: Some(output.into()),
            status: "optimized".into(),
            reason: None,
            method: None,
            quality: None,
            score: None,
            original_bytes,
            output_bytes: Some(output_bytes),
            saved_bytes: original_bytes.saturating_sub(output_bytes),
            converted: false,
            journal_id: None,
        }
    }

    fn op(id: i64, path: &str, state: OpState, created_at: i64) -> JournalEntry {
        JournalEntry {
            id,
            created_at,
            updated_at: created_at,
            source_path: path.into(),
            source_hash: "in".into(),
            output_hash: "out".into(),
            temp_path: None,
            backup_path: Some("backup".into()),
            state,
            detail: None,
        }
    }

    fn row(path: Option<&str>, recorded_at: i64) -> HistoryEntry {
        entry(path, ("in", "out"), (10, 5), recorded_at)
    }

    fn matched(entry: &HistoryEntry, ops: &[JournalEntry]) -> Option<i64> {
        replacement_of(entry, ops).map(|op| op.id)
    }

    fn linked(mut entry: HistoryEntry, id: i64) -> HistoryEntry {
        entry.journal_id = Some(id);
        entry
    }

    #[test]
    fn an_older_entry_matches_only_one_replacement_of_its_path() {
        let ops = [
            op(3, "a.jpg", OpState::Committed, 300),
            op(2, "b.jpg", OpState::Committed, 200),
            op(1, "a.jpg", OpState::Restored, 100),
        ];
        assert_eq!(matched(&row(Some("a.jpg"), 150), &ops), Some(1));
        assert_eq!(matched(&row(Some("b.jpg"), 250), &ops), Some(2));
        // Replaced, restored and replaced again with identical results: the
        // later row could be either.
        assert_eq!(matched(&row(Some("a.jpg"), 350), &ops), None);
        // Recorded before any replacement, or of another file.
        assert_eq!(matched(&row(Some("a.jpg"), 50), &ops), None);
        assert_eq!(matched(&row(Some("c.jpg"), 350), &ops), None);
        // A copy, a skip and another result are not replacements.
        let mut copy = row(Some("b.jpg"), 350);
        copy.output_path = Some("copy.jpg".into());
        assert_eq!(matched(&copy, &ops), None);
        let mut skipped = row(Some("b.jpg"), 350);
        skipped.status = "skipped".into();
        assert_eq!(matched(&skipped, &ops), None);
        let mut other = row(Some("b.jpg"), 350);
        other.output_hash = Some("different".into());
        assert_eq!(matched(&other, &ops), None);
        // Rolled back and unfinished rows never count.
        for state in [
            OpState::RolledBack,
            OpState::NeedsAttention,
            OpState::Staged,
        ] {
            let ops = [op(1, "a.jpg", state, 100)];
            assert_eq!(matched(&row(Some("a.jpg"), 150), &ops), None);
            assert_eq!(matched(&linked(row(None, 150), 1), &ops), None);
        }
    }

    #[test]
    fn an_entry_with_an_id_stands_for_exactly_that_replacement() {
        // Twice within the same second, with identical results.
        let ops = [
            op(2, "a.jpg", OpState::Committed, 100),
            op(1, "a.jpg", OpState::Restored, 100),
        ];
        assert_eq!(matched(&linked(row(Some("a.jpg"), 100), 1), &ops), Some(1));
        assert_eq!(matched(&linked(row(Some("a.jpg"), 100), 2), &ops), Some(2));
        assert_eq!(matched(&row(Some("a.jpg"), 100), &ops), None);
        // The journal stored the resolved path of a folder alias.
        assert_eq!(
            matched(&linked(row(Some("alias/a.jpg"), 100), 2), &ops),
            Some(2)
        );
        // Private: the ID finds it, fingerprints alone never do, so a copy of
        // an identical picture offers nothing.
        assert_eq!(matched(&linked(row(None, 100), 2), &ops), Some(2));
        assert_eq!(matched(&row(None, 150), &ops[..1]), None);
        // A recreated journal that reused the ID.
        assert_eq!(matched(&linked(row(None, 50), 2), &ops), None);
    }

    #[test]
    fn a_private_row_does_not_say_the_file_name() {
        let f = Fixture::new();
        let path = f.file("a.jpg", ORIGINAL);
        let mut entry = f.replace(&path, SMALLER, false);
        let named = f.offer(&entry).expect("offer");
        assert_eq!(named.row_name().as_deref(), Some("a.jpg"));
        (entry.source_path, entry.output_path) = (None, None);
        entry.journal_id = Some(named.id);
        assert_eq!(f.offer(&entry).expect("offer").row_name(), None);
    }

    #[test]
    fn a_failure_after_the_picture_is_back_is_not_a_refusal() {
        let f = Fixture::new();
        let path = f.file("a.jpg", ORIGINAL);
        let entry = f.replace(&path, SMALLER, false);
        let offer = f.offer(&entry).expect("offer");
        let failure = || WriteFailure {
            reason: ReasonCode::WriteFailed,
            detail: "journal database".into(),
        };
        assert_eq!(
            outcome(&offer, failure()),
            Err(Refusal::Failed("journal database".into()))
        );
        std::fs::write(&path, ORIGINAL).expect("put back");
        assert_eq!(outcome(&offer, failure()), Ok(()));
    }

    #[test]
    fn restores_the_original_byte_for_byte_and_only_once() {
        let f = Fixture::new();
        let path = f.file("a.jpg", ORIGINAL);
        let entry = f.replace(&path, SMALLER, false);
        let offer = f.offer(&entry).expect("offer");
        assert_eq!(offer.blocked, None);
        restore_original(&f.journal, &offer).expect("restored");
        assert_eq!(std::fs::read(&path).expect("read"), ORIGINAL);
        assert_eq!(
            restore_original(&f.journal, &offer),
            Err(Refusal::Blocked(Blocked::AlreadyRestored))
        );
        let after = f.offer(&entry).expect("offer");
        assert_eq!(after.blocked, Some(Blocked::AlreadyRestored));
    }

    /// The rows a batch really records carry what the match relies on.
    #[test]
    fn restores_what_a_batch_replaced_with_and_without_paths() {
        for privacy_mode in [false, true] {
            let dir = tempfile::tempdir().expect("tmp");
            let store = SettingsStore::at(dir.path().join("cfg").join("settings.toml"));
            let photos = dir.path().join("photos");
            std::fs::create_dir(&photos).expect("mkdir");
            let path = photos.join("a.png");
            image::RgbImage::from_fn(96, 96, |x, y| image::Rgb([(x / 8) as u8, (y / 8) as u8, 7]))
                .save(&path)
                .expect("picture");
            // Stored without compression, so that optimizing makes it smaller.
            let pixels = image::open(&path).expect("open");
            let file = std::fs::File::create(&path).expect("file");
            pixels
                .write_with_encoder(image::codecs::png::PngEncoder::new_with_quality(
                    file,
                    image::codecs::png::CompressionType::Uncompressed,
                    image::codecs::png::FilterType::NoFilter,
                ))
                .expect("encode");
            let original = std::fs::read(&path).expect("read");

            let mut settings = Settings {
                replace_originals: true,
                ..Settings::default()
            };
            settings.history.privacy_mode = privacy_mode;
            let request = settings
                .optimize_request(vec![photos.clone()], settings.profile)
                .expect("request");
            let mut job = Job::new(&settings, Some(&store), request, Some(store.clone()));
            let outcome = job.run(&Default::default(), &|_| {});
            assert!(outcome.unavailable.is_none() && outcome.history_error.is_none());
            assert_ne!(std::fs::read(&path).expect("read"), original);

            let recorded = History::open(&store.history_path())
                .expect("history")
                .recent(10)
                .expect("entries");
            assert_eq!(recorded.len(), 1);
            assert_eq!(recorded[0].source_path.is_none(), privacy_mode);
            assert!(recorded[0].journal_id.is_some());
            let offer = offers(&store.journal_path(), &recorded)
                .expect("offers")
                .remove(0)
                .expect("offer");
            assert_eq!(offer.blocked, None);
            assert_eq!(display_name(&offer.path), "a.png");
            restore_original(&store.journal_path(), &offer).expect("restored");
            assert_eq!(std::fs::read(&path).expect("read"), original);
        }
    }

    #[test]
    fn an_edited_file_is_never_overwritten() {
        let f = Fixture::new();
        let path = f.file("a.jpg", ORIGINAL);
        let entry = f.replace(&path, SMALLER, false);
        let offer = f.offer(&entry).expect("offer");

        // Same size: only the content shows the edit.
        let mut edited = SMALLER.to_vec();
        edited[0] ^= 1;
        std::fs::write(&path, &edited).expect("edit");
        assert_eq!(
            restore_original(&f.journal, &offer),
            Err(Refusal::Blocked(Blocked::Changed))
        );
        assert_eq!(std::fs::read(&path).expect("read"), edited);

        std::fs::write(&path, b"edited").expect("edit");
        assert_eq!(
            f.offer(&entry).expect("offer").blocked,
            Some(Blocked::Changed)
        );
        assert_eq!(
            restore_original(&f.journal, &offer),
            Err(Refusal::Blocked(Blocked::Changed))
        );
        assert_eq!(std::fs::read(&path).expect("read"), b"edited");

        std::fs::remove_file(&path).expect("remove");
        assert_eq!(
            f.offer(&entry).expect("offer").blocked,
            Some(Blocked::FileMissing)
        );
        assert!(restore_original(&f.journal, &offer).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_missing_or_removed_backup_is_refused() {
        let f = Fixture::new();
        let path = f.file("a.jpg", ORIGINAL);
        let entry = f.replace(&path, SMALLER, false);
        let offer = f.offer(&entry).expect("offer");
        std::fs::remove_file(f.backup_of(&offer)).expect("remove");
        assert_eq!(
            f.offer(&entry).expect("offer").blocked,
            Some(Blocked::BackupMissing)
        );
        assert_eq!(
            restore_original(&f.journal, &offer),
            Err(Refusal::Blocked(Blocked::BackupMissing))
        );
        // Retention forgets the missing backup.
        replace::prune_backups(&Journal::open(&f.journal).expect("journal"), 0, i64::MAX)
            .expect("prune");
        assert_eq!(
            f.offer(&entry).expect("offer").blocked,
            Some(Blocked::NoBackup)
        );
        assert_eq!(std::fs::read(&path).expect("read"), SMALLER);
    }

    #[test]
    fn a_file_replaced_twice_is_undone_newest_first() {
        let f = Fixture::new();
        let path = f.file("a.jpg", ORIGINAL);
        let first = f.replace(&path, SMALLER, false);
        let second = f.replace(&path, SMALLEST, false);
        let older = f.offer(&first).expect("offer");
        let newer = f.offer(&second).expect("offer");
        assert_eq!(older.blocked, Some(Blocked::ReplacedAgain));
        assert_eq!(newer.blocked, None);
        assert_ne!(older.id, newer.id);
        assert_eq!(
            restore_original(&f.journal, &older),
            Err(Refusal::Blocked(Blocked::ReplacedAgain))
        );
        assert_eq!(std::fs::read(&path).expect("read"), SMALLEST);

        restore_original(&f.journal, &newer).expect("newest");
        assert_eq!(std::fs::read(&path).expect("read"), SMALLER);
        let older = f.offer(&first).expect("offer");
        assert_eq!(older.blocked, None);
        restore_original(&f.journal, &older).expect("oldest");
        assert_eq!(std::fs::read(&path).expect("read"), ORIGINAL);
    }

    #[test]
    fn a_held_journal_and_a_missing_one() {
        let f = Fixture::new();
        // Looking never creates a journal.
        assert_eq!(f.offer(&row(Some("a.jpg"), 1)), None);
        assert!(!f.journal.parent().expect("cfg").exists());

        let path = f.file("a.jpg", ORIGINAL);
        let entry = f.replace(&path, SMALLER, false);
        let held = Journal::open(&f.journal).expect("hold");
        // History is read while a replacement holds the journal; only the
        // restore itself has to wait.
        let offer = f.offer(&entry).expect("offer");
        assert_eq!(restore_original(&f.journal, &offer), Err(Refusal::Busy));
        drop(held);
        assert_eq!(std::fs::read(&path).expect("read"), SMALLER);
    }
}
