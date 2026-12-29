use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use crate::input::Action;
use crate::list::{ListFocus, ListState, PageInfo};

/// Monotonic data/scene version used to invalidate stale previews, modals, and commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Version(pub u64);

impl Version {
    pub const fn value(self) -> u64 {
        self.0
    }

    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Unique identifier for an in-flight submitted command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubmissionId(pub u64);

/// Declarative specification of a tab/page managed by [`UiState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabSpec {
    pub id: String,
    pub order: i32,
    pub visible_rows: usize,
    pub columns: usize,
}

impl TabSpec {
    /// Creates a single-column scrollable list tab.
    pub fn list(id: impl Into<String>, order: i32, visible_rows: usize) -> Self {
        Self {
            id: id.into(),
            order,
            visible_rows,
            columns: 1,
        }
    }

    /// Creates a 2D scrollable grid tab.
    pub fn grid(id: impl Into<String>, order: i32, visible_rows: usize, columns: usize) -> Self {
        Self {
            id: id.into(),
            order,
            visible_rows,
            columns: columns.max(1),
        }
    }
}

/// Snapshot of active tab and per-tab focus/scroll memory.
///
/// Useful for cancel restoration and preserving independent focus across scopes
/// (e.g. separate equipment lists or menu sessions).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FocusSnapshot {
    pub active_tab: Option<String>,
    pub tabs: BTreeMap<String, ListFocus>,
}

/// Token binding an asynchronous or deferred preview request to a specific
/// version and selection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewToken {
    pub version: Version,
    pub selection_epoch: u64,
}

/// Focused button in a [`ConfirmModal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    Confirm,
    Cancel,
}

/// Confirmation dialog bound to a command payload and expected [`Version`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmModal<C> {
    pub id: String,
    pub command: C,
    pub expected_version: Version,
    pub selected: ConfirmChoice,
}

impl<C> ConfirmModal<C> {
    /// Creates a confirmation modal defaulting focus to [`ConfirmChoice::Confirm`].
    pub fn new(id: impl Into<String>, command: C, expected_version: Version) -> Self {
        Self {
            id: id.into(),
            command,
            expected_version,
            selected: ConfirmChoice::Confirm,
        }
    }

    pub fn with_default_choice(mut self, selected: ConfirmChoice) -> Self {
        self.selected = selected;
        self
    }
}

/// Scrollable notice, error, or tooltip modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeModal {
    pub id: String,
    pub scroll_row: usize,
    pub total_rows: usize,
    pub visible_rows: usize,
}

impl NoticeModal {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            scroll_row: 0,
            total_rows: 0,
            visible_rows: 0,
        }
    }

    pub fn with_scroll(mut self, total_rows: usize, visible_rows: usize) -> Self {
        self.total_rows = total_rows;
        self.visible_rows = visible_rows;
        self.scroll_row = 0;
        self
    }

    pub fn visible_row_range(&self) -> Range<usize> {
        if self.total_rows == 0 || self.visible_rows == 0 {
            return 0..0;
        }
        let max_scroll = self.total_rows.saturating_sub(self.visible_rows);
        let start = self.scroll_row.min(max_scroll);
        let end = (start + self.visible_rows).min(self.total_rows);
        start..end
    }

    fn max_scroll(&self) -> usize {
        self.total_rows.saturating_sub(self.visible_rows)
    }
}

/// Modal dialog managed on [`UiState`]'s exclusive-input stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Modal<C> {
    Confirm(ConfirmModal<C>),
    Notice(NoticeModal),
}

impl<C> Modal<C> {
    pub fn id(&self) -> &str {
        match self {
            Self::Confirm(m) => &m.id,
            Self::Notice(m) => &m.id,
        }
    }
}

/// One-shot command emitted when a [`ConfirmModal`] is confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSubmission<C> {
    pub id: SubmissionId,
    pub version: Version,
    pub modal_id: String,
    pub command: C,
}

/// Reason why a confirmation attempt did not submit a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitBlockedReason {
    /// A previous submission is still awaiting host resolution.
    AlreadyPending,
    /// Data/scene version changed since the confirmation modal was opened.
    VersionMismatch { expected: Version, current: Version },
}

/// Host outcome passed to [`UiState::resolve_command`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandResolution {
    /// Command succeeded; closes the modal, clears preview, and optionally sets `new_version`.
    Succeeded { new_version: Option<Version> },
    /// Command failed or was rejected; unlocks input, closes the modal, and preserves focus.
    Failed,
}

/// Result of calling [`UiState::resolve_command`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveStatus {
    /// Matched the active pending submission and updated UI state.
    Applied,
    /// Ignored because the submission ID or version is no longer active.
    IgnoredStale,
}

/// Semantic UI event produced by [`UiState::handle_action`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event<C> {
    None,
    FocusChanged,
    TabChanged { tab_id: String },
    ItemActivated { tab_id: String, item_id: String },
    ModalClosed { id: String },
    PreviewCancelled,
    CommandSubmitted(PendingSubmission<C>),
    SubmitBlocked(SubmitBlockedReason),
    ExitRequested,
}

/// Result of dispatching one [`Action`] into [`UiState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchOutcome<C> {
    /// `true` when the UI consumed the input (do not forward to underlying host/game UI).
    pub consumed: bool,
    pub event: Event<C>,
}

impl<C> DispatchOutcome<C> {
    const fn ignored() -> Self {
        Self {
            consumed: false,
            event: Event::None,
        }
    }

    const fn consumed(event: Event<C>) -> Self {
        Self {
            consumed: true,
            event,
        }
    }
}

/// Borrowed view of the current frame's renderable UI state.
#[derive(Debug, PartialEq, Eq)]
pub struct RenderView<'a, C, P = ()> {
    pub active: bool,
    pub version: Version,
    pub tabs: &'a [String],
    pub active_tab_id: Option<&'a str>,
    pub selected_id: Option<&'a str>,
    pub visible_range: Range<usize>,
    pub visible_items: &'a [String],
    pub unused_visible_rows: usize,
    pub page_info: PageInfo,
    pub top_modal: Option<&'a Modal<C>>,
    pub pending: bool,
    pub preview: Option<&'a P>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewScope {
    Version(Version),
    Token(PreviewToken),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ActivePreview<P> {
    scope: PreviewScope,
    data: P,
}

/// Domain-agnostic UI state machine supporting deterministic tabs, stable-ID focus
/// recovery, scrolling/pagination, exclusive modal input, one-shot confirmation,
/// cancel restoration, and version invalidation.
#[derive(Debug, Clone)]
pub struct UiState<C, P = ()> {
    active: bool,
    version: Version,
    selection_epoch: u64,
    next_submission_id: u64,
    visible_tabs: Vec<String>,
    tab_states: BTreeMap<String, ListState>,
    active_tab: Option<String>,
    fallback_tab: Option<String>,
    modal_stack: Vec<Modal<C>>,
    pre_modal_focus: Option<FocusSnapshot>,
    pending_command: Option<PendingSubmission<C>>,
    active_preview: Option<ActivePreview<P>>,
}

impl<C, P> Default for UiState<C, P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C, P> UiState<C, P> {
    /// Creates an active UI state machine starting at `Version(0)`.
    pub fn new() -> Self {
        Self {
            active: true,
            version: Version(0),
            selection_epoch: 0,
            next_submission_id: 1,
            visible_tabs: Vec::new(),
            tab_states: BTreeMap::new(),
            active_tab: None,
            fallback_tab: None,
            modal_stack: Vec::new(),
            pre_modal_focus: None,
            pending_command: None,
            active_preview: None,
        }
    }

    /// Re-opens the UI while preserving remembered per-tab focus and scroll state.
    pub fn open(&mut self) {
        self.active = true;
    }

    /// Closes the UI, clears modals, previews, and pending commands, and yields input
    /// control back to the host (`consumed == false`).
    pub fn close(&mut self) {
        self.active = false;
        self.modal_stack.clear();
        self.pre_modal_focus = None;
        self.pending_command = None;
        self.active_preview = None;
        self.bump_selection_epoch();
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn version(&self) -> Version {
        self.version
    }

    /// Advances the version by 1 and invalidates active previews and in-flight commands.
    pub fn bump_version(&mut self) -> Version {
        let next = self.version.next();
        self.set_version(next);
        next
    }

    /// Sets an explicit version and invalidates active previews and in-flight commands.
    ///
    /// Any already-open [`ConfirmModal`] with an older `expected_version` will be
    /// rejected with [`SubmitBlockedReason::VersionMismatch`] if confirmed.
    pub fn set_version(&mut self, version: Version) {
        self.version = version;
        self.pending_command = None;
        self.active_preview = None;
        self.bump_selection_epoch();
    }

    /// Sets an optional preferred fallback tab ID used when the active tab disappears.
    /// If not set or unavailable, falls back to the first visible tab.
    pub fn set_fallback_tab(&mut self, tab_id: Option<impl Into<String>>) {
        self.fallback_tab = tab_id.map(Into::into);
    }

    /// Synchronizes the visible tabs deterministically by `(order, id)`, independent of
    /// registration order, while preserving per-tab focus and scroll memory.
    pub fn sync_tabs<I>(&mut self, specs: I)
    where
        I: IntoIterator<Item = TabSpec>,
    {
        let mut deduped: Vec<TabSpec> = specs.into_iter().collect();
        deduped.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.order.cmp(&b.order)));
        deduped.dedup_by(|a, b| a.id == b.id);
        deduped.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));

        self.visible_tabs.clear();
        self.visible_tabs.reserve(deduped.len());

        for spec in deduped {
            self.tab_states
                .entry(spec.id.clone())
                .and_modify(|list| list.set_viewport(spec.visible_rows, spec.columns))
                .or_insert_with(|| ListState::grid(spec.visible_rows, spec.columns));
            self.visible_tabs.push(spec.id);
        }

        let prev_active = self.active_tab.clone();
        let active_still_visible = self
            .active_tab
            .as_ref()
            .is_some_and(|id| self.visible_tabs.contains(id));

        if !active_still_visible {
            self.active_tab = self
                .fallback_tab
                .as_ref()
                .filter(|id| self.visible_tabs.contains(*id))
                .cloned()
                .or_else(|| self.visible_tabs.first().cloned());
        }

        if self.active_tab != prev_active {
            self.bump_selection_epoch();
        }
    }

    /// Replaces the item IDs of `tab_id` while preserving stable-ID focus recovery.
    pub fn sync_tab_items<I, S>(&mut self, tab_id: &str, items: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let is_active = self.active_tab.as_deref() == Some(tab_id);
        let prev_selected = if is_active {
            self.selected_id().map(String::from)
        } else {
            None
        };

        let list = self
            .tab_states
            .entry(String::from(tab_id))
            .or_insert_with(|| ListState::new(1));
        list.sync_items(items);

        if is_active {
            let now_selected = self.selected_id().map(String::from);
            if now_selected != prev_selected {
                self.bump_selection_epoch();
            }
        }
    }

    /// Programmatically selects a visible tab by ID.
    pub fn select_tab(&mut self, tab_id: &str) -> bool {
        if !self.visible_tabs.iter().any(|id| id == tab_id) {
            return false;
        }
        if self.active_tab.as_deref() == Some(tab_id) {
            return false;
        }
        self.active_tab = Some(String::from(tab_id));
        self.bump_selection_epoch();
        true
    }

    /// Programmatically selects an item by stable ID on the currently active tab.
    pub fn select_item_id(&mut self, item_id: &str) -> bool {
        let Some(tab_id) = self.active_tab.clone() else {
            return false;
        };
        let Some(list) = self.tab_states.get_mut(&tab_id) else {
            return false;
        };
        let changed = list.select_id(item_id);
        if changed {
            self.bump_selection_epoch();
        }
        changed
    }

    /// Captures the current active tab and all remembered per-tab focus states.
    pub fn snapshot_focus(&self) -> FocusSnapshot {
        let mut tabs = BTreeMap::new();
        for (id, state) in &self.tab_states {
            tabs.insert(id.clone(), state.snapshot_focus());
        }
        FocusSnapshot {
            active_tab: self.active_tab.clone(),
            tabs,
        }
    }

    /// Restores a previously captured [`FocusSnapshot`].
    pub fn restore_focus(&mut self, snapshot: &FocusSnapshot) {
        let prev_active = self.active_tab.clone();
        let prev_selected = self.selected_id().map(String::from);

        for (id, focus) in &snapshot.tabs {
            self.tab_states
                .entry(id.clone())
                .or_insert_with(|| ListState::new(1))
                .restore_focus(focus);
        }

        if let Some(target_tab) = &snapshot.active_tab
            && (self.visible_tabs.is_empty() || self.visible_tabs.contains(target_tab))
        {
            self.active_tab = Some(target_tab.clone());
        }

        let now_selected = self.selected_id().map(String::from);
        if self.active_tab != prev_active || now_selected != prev_selected {
            self.bump_selection_epoch();
        }
    }

    /// Returns a token for the current `(version, selection_epoch)` pair.
    pub fn preview_token(&self) -> PreviewToken {
        PreviewToken {
            version: self.version,
            selection_epoch: self.selection_epoch,
        }
    }

    /// Applies a preview only if `token` still matches the current version and selection.
    ///
    /// Returns `false` and discards `preview` if the cursor, tab, or version has moved on.
    /// A token-scoped preview is automatically cleared when selection or version changes.
    pub fn apply_preview_for_token(&mut self, token: PreviewToken, preview: P) -> bool {
        if token != self.preview_token() {
            return false;
        }
        self.active_preview = Some(ActivePreview {
            scope: PreviewScope::Token(token),
            data: preview,
        });
        true
    }

    /// Applies a candidate preview bound to `version` (persists across tab switches and
    /// row scrolling until cancelled, cleared, committed, or invalidated by a version change).
    ///
    /// Returns `false` and discards `preview` if `version != self.version()`.
    pub fn apply_preview_for_version(&mut self, version: Version, preview: P) -> bool {
        if version != self.version {
            return false;
        }
        self.active_preview = Some(ActivePreview {
            scope: PreviewScope::Version(version),
            data: preview,
        });
        true
    }

    pub fn clear_preview(&mut self) {
        self.active_preview = None;
    }

    pub fn active_preview(&self) -> Option<&P> {
        self.active_preview.as_ref().map(|p| &p.data)
    }

    /// Pushes a modal dialog onto the exclusive-input modal stack.
    pub fn push_modal(&mut self, modal: Modal<C>) {
        if self.modal_stack.is_empty() {
            self.pre_modal_focus = Some(self.snapshot_focus());
        }
        self.modal_stack.push(modal);
    }

    pub fn top_modal(&self) -> Option<&Modal<C>> {
        self.modal_stack.last()
    }

    pub fn has_modal(&self) -> bool {
        !self.modal_stack.is_empty()
    }

    pub fn is_pending(&self) -> bool {
        self.pending_command.is_some()
    }

    pub fn pending_submission(&self) -> Option<&PendingSubmission<C>> {
        self.pending_command.as_ref()
    }

    /// Resolves an in-flight command previously emitted via [`Event::CommandSubmitted`].
    ///
    /// Ignores stale resolutions whose `submission_id` or version no longer match.
    pub fn resolve_command(
        &mut self,
        submission_id: SubmissionId,
        resolution: CommandResolution,
    ) -> ResolveStatus {
        let Some(pending) = &self.pending_command else {
            return ResolveStatus::IgnoredStale;
        };
        if pending.id != submission_id || pending.version != self.version {
            return ResolveStatus::IgnoredStale;
        }

        let modal_id = pending.modal_id.clone();
        self.pending_command = None;

        if self
            .modal_stack
            .last()
            .is_some_and(|m| matches!(m, Modal::Confirm(_)) && m.id() == modal_id)
        {
            self.modal_stack.pop();
        }

        match resolution {
            CommandResolution::Succeeded { new_version } => {
                self.active_preview = None;
                if self.modal_stack.is_empty() {
                    self.pre_modal_focus = None;
                }
                if let Some(version) = new_version {
                    self.version = version;
                    self.bump_selection_epoch();
                }
            }
            CommandResolution::Failed => {
                if self.modal_stack.is_empty()
                    && let Some(focus) = self.pre_modal_focus.take()
                {
                    self.restore_focus(&focus);
                }
            }
        }

        ResolveStatus::Applied
    }

    /// Dispatches one player [`Action`] into the state machine.
    ///
    /// Priority:
    /// 1. Inactive UI ignores input (`consumed: false`).
    /// 2. Pending in-flight command locks inputs (`consumed: true`).
    /// 3. Top modal exclusively consumes all input (`consumed: true`).
    /// 4. Active tab/list navigation, preview cancel, item activation, or top-level exit.
    pub fn handle_action(&mut self, action: Action) -> DispatchOutcome<C>
    where
        C: Clone,
    {
        if !self.active {
            return DispatchOutcome::ignored();
        }

        if self.pending_command.is_some() {
            return match action {
                Action::Confirm => DispatchOutcome::consumed(Event::SubmitBlocked(
                    SubmitBlockedReason::AlreadyPending,
                )),
                _ => DispatchOutcome::consumed(Event::None),
            };
        }

        if !self.modal_stack.is_empty() {
            return self.handle_modal_action(action);
        }

        match action {
            Action::PrevTab => self.switch_tab(-1),
            Action::NextTab => self.switch_tab(1),
            Action::MoveUp
            | Action::MoveDown
            | Action::MoveLeft
            | Action::MoveRight
            | Action::PrevPage
            | Action::NextPage => self.handle_list_navigation(action),
            Action::Confirm => {
                if let (Some(tab_id), Some(item_id)) = (
                    self.active_tab.clone(),
                    self.selected_id().map(String::from),
                ) {
                    DispatchOutcome::consumed(Event::ItemActivated { tab_id, item_id })
                } else {
                    DispatchOutcome::consumed(Event::None)
                }
            }
            Action::Cancel => {
                if self.active_preview.take().is_some() {
                    DispatchOutcome::consumed(Event::PreviewCancelled)
                } else {
                    DispatchOutcome::consumed(Event::ExitRequested)
                }
            }
        }
    }

    pub fn tabs(&self) -> &[String] {
        &self.visible_tabs
    }

    pub fn active_tab_id(&self) -> Option<&str> {
        self.active_tab.as_deref()
    }

    pub fn active_list(&self) -> Option<&ListState> {
        self.active_tab
            .as_deref()
            .and_then(|id| self.tab_states.get(id))
    }

    pub fn tab_list(&self, tab_id: &str) -> Option<&ListState> {
        self.tab_states.get(tab_id)
    }

    pub fn selected_id(&self) -> Option<&str> {
        self.active_list().and_then(ListState::selected_id)
    }

    pub fn visible_range(&self) -> Range<usize> {
        self.active_list()
            .map(ListState::visible_range)
            .unwrap_or(0..0)
    }

    pub fn visible_items(&self) -> &[String] {
        self.active_list()
            .map(ListState::visible_items)
            .unwrap_or(&[])
    }

    pub fn unused_visible_rows(&self) -> usize {
        self.active_list()
            .map(ListState::unused_visible_rows)
            .unwrap_or(0)
    }

    pub fn page_info(&self) -> PageInfo {
        self.active_list()
            .map(ListState::page_info)
            .unwrap_or_default()
    }

    /// Returns a borrowed render snapshot containing visible range, selection, page info,
    /// active modal, pending flag, and active preview.
    pub fn render_view(&self) -> RenderView<'_, C, P> {
        RenderView {
            active: self.active,
            version: self.version,
            tabs: &self.visible_tabs,
            active_tab_id: self.active_tab_id(),
            selected_id: self.selected_id(),
            visible_range: self.visible_range(),
            visible_items: self.visible_items(),
            unused_visible_rows: self.unused_visible_rows(),
            page_info: self.page_info(),
            top_modal: self.top_modal(),
            pending: self.is_pending(),
            preview: self.active_preview(),
        }
    }

    fn handle_modal_action(&mut self, action: Action) -> DispatchOutcome<C>
    where
        C: Clone,
    {
        enum ModalStep<C> {
            Consumed(Event<C>),
            CloseTop,
            Submit {
                modal_id: String,
                command: C,
                expected_version: Version,
            },
        }

        let step = match self.modal_stack.last_mut() {
            Some(Modal::Confirm(confirm)) => match action {
                Action::MoveLeft | Action::MoveRight | Action::MoveUp | Action::MoveDown => {
                    confirm.selected = match confirm.selected {
                        ConfirmChoice::Confirm => ConfirmChoice::Cancel,
                        ConfirmChoice::Cancel => ConfirmChoice::Confirm,
                    };
                    ModalStep::Consumed(Event::FocusChanged)
                }
                Action::PrevTab | Action::NextTab | Action::PrevPage | Action::NextPage => {
                    ModalStep::Consumed(Event::None)
                }
                Action::Cancel => ModalStep::CloseTop,
                Action::Confirm => match confirm.selected {
                    ConfirmChoice::Cancel => ModalStep::CloseTop,
                    ConfirmChoice::Confirm => ModalStep::Submit {
                        modal_id: confirm.id.clone(),
                        command: confirm.command.clone(),
                        expected_version: confirm.expected_version,
                    },
                },
            },
            Some(Modal::Notice(notice)) => match action {
                Action::MoveUp => {
                    if notice.scroll_row > 0 {
                        notice.scroll_row -= 1;
                        ModalStep::Consumed(Event::FocusChanged)
                    } else {
                        ModalStep::Consumed(Event::None)
                    }
                }
                Action::MoveDown => {
                    let max = notice.max_scroll();
                    if notice.scroll_row < max {
                        notice.scroll_row += 1;
                        ModalStep::Consumed(Event::FocusChanged)
                    } else {
                        ModalStep::Consumed(Event::None)
                    }
                }
                Action::PrevPage => {
                    let next = notice.scroll_row.saturating_sub(notice.visible_rows);
                    if next != notice.scroll_row {
                        notice.scroll_row = next;
                        ModalStep::Consumed(Event::FocusChanged)
                    } else {
                        ModalStep::Consumed(Event::None)
                    }
                }
                Action::NextPage => {
                    let max = notice.max_scroll();
                    let next = (notice.scroll_row + notice.visible_rows).min(max);
                    if next != notice.scroll_row {
                        notice.scroll_row = next;
                        ModalStep::Consumed(Event::FocusChanged)
                    } else {
                        ModalStep::Consumed(Event::None)
                    }
                }
                Action::MoveLeft | Action::MoveRight | Action::PrevTab | Action::NextTab => {
                    ModalStep::Consumed(Event::None)
                }
                Action::Confirm | Action::Cancel => ModalStep::CloseTop,
            },
            None => return DispatchOutcome::consumed(Event::None),
        };

        match step {
            ModalStep::Consumed(event) => DispatchOutcome::consumed(event),
            ModalStep::CloseTop => {
                let closed = self.modal_stack.pop().expect("modal stack non-empty");
                let id = String::from(closed.id());
                if self.modal_stack.is_empty()
                    && let Some(focus) = self.pre_modal_focus.take()
                {
                    self.restore_focus(&focus);
                }
                DispatchOutcome::consumed(Event::ModalClosed { id })
            }
            ModalStep::Submit {
                modal_id,
                command,
                expected_version,
            } => {
                if expected_version != self.version {
                    return DispatchOutcome::consumed(Event::SubmitBlocked(
                        SubmitBlockedReason::VersionMismatch {
                            expected: expected_version,
                            current: self.version,
                        },
                    ));
                }

                let id = SubmissionId(self.next_submission_id);
                self.next_submission_id = self.next_submission_id.wrapping_add(1);
                let submission = PendingSubmission {
                    id,
                    version: self.version,
                    modal_id,
                    command,
                };
                self.pending_command = Some(submission.clone());
                DispatchOutcome::consumed(Event::CommandSubmitted(submission))
            }
        }
    }

    fn switch_tab(&mut self, delta: isize) -> DispatchOutcome<C> {
        let len = self.visible_tabs.len();
        if len <= 1 {
            return DispatchOutcome::consumed(Event::None);
        }

        let current_idx = self
            .active_tab
            .as_deref()
            .and_then(|id| self.visible_tabs.iter().position(|t| t == id))
            .unwrap_or(0);

        let next_idx = if delta >= 0 {
            (current_idx + delta as usize) % len
        } else {
            (current_idx + len - ((-delta) as usize % len)) % len
        };

        let next_id = self.visible_tabs[next_idx].clone();
        self.active_tab = Some(next_id.clone());
        self.bump_selection_epoch();
        DispatchOutcome::consumed(Event::TabChanged { tab_id: next_id })
    }

    fn handle_list_navigation(&mut self, action: Action) -> DispatchOutcome<C> {
        let Some(tab_id) = self.active_tab.clone() else {
            return DispatchOutcome::consumed(Event::None);
        };
        let Some(list) = self.tab_states.get_mut(&tab_id) else {
            return DispatchOutcome::consumed(Event::None);
        };

        let moved = match action {
            Action::MoveUp => list.move_up(),
            Action::MoveDown => list.move_down(),
            Action::MoveLeft => list.move_left(),
            Action::MoveRight => list.move_right(),
            Action::PrevPage => list.prev_page(),
            Action::NextPage => list.next_page(),
            _ => false,
        };

        if moved {
            self.bump_selection_epoch();
            DispatchOutcome::consumed(Event::FocusChanged)
        } else {
            DispatchOutcome::consumed(Event::None)
        }
    }

    fn bump_selection_epoch(&mut self) {
        self.selection_epoch = self.selection_epoch.wrapping_add(1);
        if let Some(preview) = &self.active_preview {
            let stale = match preview.scope {
                PreviewScope::Token(tok) => {
                    tok.version != self.version || tok.selection_epoch != self.selection_epoch
                }
                PreviewScope::Version(ver) => ver != self.version,
            };
            if stale {
                self.active_preview = None;
            }
        }
    }
}
