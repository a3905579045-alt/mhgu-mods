use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// 0-based page position and total page count for a paginated list or grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PageInfo {
    pub current: usize,
    pub total: usize,
}

/// Serializable/cloneable focus memory for a single list or grid view.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListFocus {
    pub selected_id: Option<String>,
    pub scroll_row: usize,
}

/// Stable-ID focus, scrolling, and pagination state for a vertical list or 2D grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListState {
    items: Vec<String>,
    selected_index: Option<usize>,
    remembered_id: Option<String>,
    scroll_row: usize,
    visible_rows: usize,
    columns: usize,
}

impl ListState {
    /// Creates a single-column scrollable list with `visible_rows` viewport rows.
    pub fn new(visible_rows: usize) -> Self {
        Self::grid(visible_rows, 1)
    }

    /// Creates a 2D scrollable grid with `visible_rows` viewport rows and `columns` per row.
    /// `columns` is clamped to at least 1.
    pub fn grid(visible_rows: usize, columns: usize) -> Self {
        Self {
            items: Vec::new(),
            selected_index: None,
            remembered_id: None,
            scroll_row: 0,
            visible_rows,
            columns: columns.max(1),
        }
    }

    /// Updates viewport dimensions and keeps focus/scroll within bounds.
    pub fn set_viewport(&mut self, visible_rows: usize, columns: usize) {
        self.visible_rows = visible_rows;
        self.columns = columns.max(1);
        self.clamp_and_ensure_visible();
    }

    /// Replaces the ordered item IDs while recovering focus by stable ID.
    ///
    /// Recovery priority:
    /// 1. Exact match on the currently/previously focused stable ID.
    /// 2. Nearest valid index to the previous selection (e.g. after item removal).
    /// 3. Index `0` if non-empty, or `None` when empty.
    pub fn sync_items<I, S>(&mut self, items: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let prev_index = self.selected_index;
        self.items = items.into_iter().map(Into::into).collect();

        if self.items.is_empty() {
            self.selected_index = None;
            self.scroll_row = 0;
            return;
        }

        let resolved = self
            .remembered_id
            .as_deref()
            .and_then(|id| self.items.iter().position(|item| item == id))
            .or_else(|| prev_index.map(|idx| idx.min(self.items.len() - 1)))
            .unwrap_or(0);

        // Sorting can move the selected row to another page. Show the whole destination
        // page, including any rows above the selection, instead of clipping its beginning.
        if prev_index != Some(resolved) && self.visible_rows > 0 {
            let row = resolved / self.columns;
            if row < self.scroll_row || row >= self.scroll_row.saturating_add(self.visible_rows) {
                self.scroll_row = row / self.visible_rows * self.visible_rows;
            }
        }
        self.selected_index = Some(resolved);
        self.remembered_id = Some(self.items[resolved].clone());
        self.clamp_and_ensure_visible();
    }

    /// Focuses an item by stable ID if present in the current item list.
    pub fn select_id(&mut self, id: &str) -> bool {
        let Some(idx) = self.items.iter().position(|item| item == id) else {
            return false;
        };
        let changed = self.selected_index != Some(idx);
        self.selected_index = Some(idx);
        self.remembered_id = Some(self.items[idx].clone());
        self.clamp_and_ensure_visible();
        changed
    }

    /// Captures the current focus and scroll row for later restoration.
    pub fn snapshot_focus(&self) -> ListFocus {
        ListFocus {
            selected_id: self
                .selected_id()
                .map(String::from)
                .or_else(|| self.remembered_id.clone()),
            scroll_row: self.scroll_row,
        }
    }

    /// Restores a previously captured focus snapshot.
    ///
    /// Works whether called before or after [`Self::sync_items`].
    pub fn restore_focus(&mut self, focus: &ListFocus) {
        self.remembered_id = focus.selected_id.clone();
        self.scroll_row = focus.scroll_row;

        if self.items.is_empty() {
            self.selected_index = None;
            return;
        }

        let resolved = self
            .remembered_id
            .as_deref()
            .and_then(|id| self.items.iter().position(|item| item == id))
            .or_else(|| self.selected_index.map(|idx| idx.min(self.items.len() - 1)))
            .unwrap_or(0);

        // A focus snapshot can arrive while the previous system's rows are still on screen.
        // Do not overwrite its target with the temporary fallback.
        self.selected_index = Some(resolved);
        self.clamp_and_ensure_visible();
    }

    pub fn move_up(&mut self) -> bool {
        let Some(idx) = self.selected_index else {
            return false;
        };
        if idx < self.columns {
            return false;
        }
        self.set_index(idx - self.columns)
    }

    pub fn move_down(&mut self) -> bool {
        let Some(idx) = self.selected_index else {
            return false;
        };
        let row = idx / self.columns;
        let last_row = self.total_rows().saturating_sub(1);
        if row >= last_row {
            return false;
        }
        let target = (idx + self.columns).min(self.items.len() - 1);
        self.set_index(target)
    }

    pub fn move_left(&mut self) -> bool {
        let Some(idx) = self.selected_index else {
            return false;
        };
        if self.columns <= 1 || idx % self.columns == 0 {
            return false;
        }
        self.set_index(idx - 1)
    }

    pub fn move_right(&mut self) -> bool {
        let Some(idx) = self.selected_index else {
            return false;
        };
        if self.columns <= 1 {
            return false;
        }
        let col = idx % self.columns;
        if col + 1 >= self.columns || idx + 1 >= self.items.len() {
            return false;
        }
        self.set_index(idx + 1)
    }

    /// Moves one page backward while preserving row/column offset as closely as possible.
    pub fn prev_page(&mut self) -> bool {
        let Some(idx) = self.selected_index else {
            return false;
        };
        if self.visible_rows == 0 {
            return false;
        }

        let prev_idx = idx;
        let prev_scroll = self.scroll_row;

        let cur_row = idx / self.columns;
        let cur_col = idx % self.columns;
        let target_row = cur_row.saturating_sub(self.visible_rows);
        let target_idx = (target_row * self.columns + cur_col).min(self.items.len() - 1);

        self.scroll_row = self.scroll_row.saturating_sub(self.visible_rows);
        self.selected_index = Some(target_idx);
        self.remembered_id = Some(self.items[target_idx].clone());
        self.clamp_and_ensure_visible();

        self.selected_index != Some(prev_idx) || self.scroll_row != prev_scroll
    }

    /// Moves one page forward while preserving row/column offset as closely as possible.
    pub fn next_page(&mut self) -> bool {
        let Some(idx) = self.selected_index else {
            return false;
        };
        if self.visible_rows == 0 {
            return false;
        }

        let prev_idx = idx;
        let prev_scroll = self.scroll_row;

        let cur_row = idx / self.columns;
        let cur_col = idx % self.columns;
        let last_row = self.total_rows().saturating_sub(1);
        let target_row = (cur_row + self.visible_rows).min(last_row);
        let target_idx = (target_row * self.columns + cur_col).min(self.items.len() - 1);

        let max_scroll = self.max_scroll_row();
        self.scroll_row = (self.scroll_row + self.visible_rows).min(max_scroll);
        self.selected_index = Some(target_idx);
        self.remembered_id = Some(self.items[target_idx].clone());
        self.clamp_and_ensure_visible();

        self.selected_index != Some(prev_idx) || self.scroll_row != prev_scroll
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }

    pub fn visible_rows(&self) -> usize {
        self.visible_rows
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn total_rows(&self) -> usize {
        self.items.len().div_ceil(self.columns)
    }

    pub fn scroll_row(&self) -> usize {
        self.scroll_row
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.selected_index
    }

    pub fn selected_id(&self) -> Option<&str> {
        self.selected_index
            .and_then(|idx| self.items.get(idx))
            .map(String::as_str)
    }

    /// Row range currently visible inside the viewport.
    pub fn visible_row_range(&self) -> Range<usize> {
        if self.items.is_empty() || self.visible_rows == 0 {
            return 0..0;
        }
        let start = self.scroll_row.min(self.total_rows());
        let end = (start + self.visible_rows).min(self.total_rows());
        start..end
    }

    /// Item index range currently visible inside the viewport.
    pub fn visible_range(&self) -> Range<usize> {
        if self.items.is_empty() || self.visible_rows == 0 {
            return 0..0;
        }
        let start = (self.scroll_row * self.columns).min(self.items.len());
        let end = ((self.scroll_row + self.visible_rows) * self.columns).min(self.items.len());
        start..end
    }

    /// Slice of item IDs currently visible inside the viewport.
    pub fn visible_items(&self) -> &[String] {
        &self.items[self.visible_range()]
    }

    /// Number of trailing viewport rows that have no item (useful for clearing reused rows).
    pub fn unused_visible_rows(&self) -> usize {
        self.visible_rows
            .saturating_sub(self.visible_row_range().len())
    }

    /// Returns 0-based current page index and total page count.
    pub fn page_info(&self) -> PageInfo {
        if self.items.is_empty() || self.visible_rows == 0 {
            return PageInfo {
                current: 0,
                total: 0,
            };
        }
        let total = self.total_rows().div_ceil(self.visible_rows);
        let sel_row = self.selected_index.unwrap_or(0) / self.columns;
        let current = (sel_row / self.visible_rows).min(total - 1);
        PageInfo { current, total }
    }

    fn set_index(&mut self, target: usize) -> bool {
        let prev = self.selected_index;
        let prev_scroll = self.scroll_row;
        self.selected_index = Some(target);
        self.remembered_id = Some(self.items[target].clone());
        self.clamp_and_ensure_visible();
        self.selected_index != prev || self.scroll_row != prev_scroll
    }

    fn max_scroll_row(&self) -> usize {
        self.total_rows().saturating_sub(self.visible_rows)
    }

    fn clamp_and_ensure_visible(&mut self) {
        if self.items.is_empty() || self.visible_rows == 0 {
            self.scroll_row = 0;
            return;
        }

        self.scroll_row = self.scroll_row.min(self.max_scroll_row());

        if let Some(idx) = self.selected_index {
            let sel_row = idx / self.columns;
            if sel_row < self.scroll_row {
                self.scroll_row = sel_row;
            } else if sel_row >= self.scroll_row + self.visible_rows {
                self.scroll_row = sel_row + 1 - self.visible_rows;
            }
            self.scroll_row = self.scroll_row.min(self.max_scroll_row());
        }
    }
}
