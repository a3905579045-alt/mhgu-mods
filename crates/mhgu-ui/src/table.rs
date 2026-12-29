use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

/// Default display string for a missing row or missing field.
pub const MISSING_DISPLAY: &str = "—";

/// Typed read-only cell value stored in a [`TableRow`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellValue {
    Int(i64),
    Bool(bool),
    Text(String),
}

impl fmt::Display for CellValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(v) => write!(f, "{v}"),
            Self::Bool(v) => write!(f, "{v}"),
            Self::Text(v) => f.write_str(v),
        }
    }
}

impl From<i64> for CellValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<i32> for CellValue {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<u32> for CellValue {
    fn from(value: u32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<bool> for CellValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<&str> for CellValue {
    fn from(value: &str) -> Self {
        Self::Text(String::from(value))
    }
}

impl From<String> for CellValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

/// How a column interprets numeric differences between current and candidate snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompareDirection {
    /// No better/worse polarity; only reports whether values differ.
    #[default]
    None,
    /// Higher numeric value is better.
    HigherIsBetter,
    /// Lower numeric value is better.
    LowerIsBetter,
}

/// Where a column reads its cell value from a [`TableRow`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnSource {
    /// Reads the row's stable key as [`CellValue::Text`].
    RowKey,
    /// Reads a named field from [`TableRow::fields`].
    Field(String),
}

/// Declarative column schema for table rendering and comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnSpec {
    pub id: String,
    pub source: ColumnSource,
    pub compare: CompareDirection,
}

impl ColumnSpec {
    /// Creates a column backed by the row's stable key.
    pub fn key(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            source: ColumnSource::RowKey,
            compare: CompareDirection::None,
        }
    }

    /// Creates a column backed by a named row field.
    pub fn field(id: impl Into<String>, field: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            source: ColumnSource::Field(field.into()),
            compare: CompareDirection::None,
        }
    }

    /// Sets the numeric comparison direction for this column.
    pub fn with_compare(mut self, compare: CompareDirection) -> Self {
        self.compare = compare;
        self
    }

    fn extract(&self, row: &TableRow) -> Option<CellValue> {
        match &self.source {
            ColumnSource::RowKey => Some(CellValue::Text(row.key.clone())),
            ColumnSource::Field(name) => row.fields.get(name).cloned(),
        }
    }
}

/// Single keyed record inside a [`TableSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    pub key: String,
    pub fields: BTreeMap<String, CellValue>,
}

impl TableRow {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            fields: BTreeMap::new(),
        }
    }

    pub fn with_field(mut self, name: impl Into<String>, value: impl Into<CellValue>) -> Self {
        self.fields.insert(name.into(), value.into());
        self
    }

    pub fn field(&self, name: &str) -> Option<&CellValue> {
        self.fields.get(name)
    }
}

/// Read-only snapshot of rows keyed by stable row IDs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableSnapshot {
    rows: Vec<TableRow>,
}

impl TableSnapshot {
    pub fn new() -> Self {
        Self { rows: Vec::new() }
    }

    pub fn with_row(mut self, row: TableRow) -> Self {
        self.rows.push(row);
        self
    }

    pub fn push(&mut self, row: TableRow) {
        self.rows.push(row);
    }

    pub fn rows(&self) -> &[TableRow] {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

impl FromIterator<TableRow> for TableSnapshot {
    fn from_iter<T: IntoIterator<Item = TableRow>>(iter: T) -> Self {
        Self {
            rows: iter.into_iter().collect(),
        }
    }
}

/// Ordering applied to aligned rows after taking the union of row keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowSortOrder {
    /// Deterministic ascending order by stable row key.
    #[default]
    KeyAsc,
    /// Rows with changes (or added/removed) first, then unchanged rows; ties broken by key ascending.
    ChangedFirst,
    /// Preserve current snapshot row order first, followed by candidate-only rows in candidate order.
    PreserveCurrentThenAdded,
}

/// Polarity of a numeric difference when a column has a [`CompareDirection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    Better,
    Worse,
    Neutral,
}

/// Semantic difference between a current cell and a candidate cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellChange {
    /// Both sides omit the row or field.
    BothMissing,
    /// Only the candidate side has a value (missing on current is never treated as 0).
    Added,
    /// Only the current side has a value (missing on candidate is never treated as 0).
    Removed,
    /// Both sides have equal values on a non-directional column.
    Unchanged,
    /// Both sides have different values on a non-directional or non-numeric column.
    Changed,
    /// Both sides have integer values on a directional column.
    Numeric { delta: i64, trend: Trend },
}

impl CellChange {
    pub fn is_changed(self) -> bool {
        match self {
            Self::BothMissing | Self::Unchanged => false,
            Self::Numeric { delta, .. } => delta != 0,
            Self::Added | Self::Removed | Self::Changed => true,
        }
    }

    /// Returns the numeric delta when both sides provide integers on a directional column.
    /// Always returns `None` when either side is missing.
    pub fn delta(self) -> Option<i64> {
        match self {
            Self::Numeric { delta, .. } => Some(delta),
            _ => None,
        }
    }

    pub fn trend(self) -> Option<Trend> {
        match self {
            Self::Numeric { trend, .. } => Some(trend),
            _ => None,
        }
    }

    /// Formats a numeric delta with an explicit `+` sign for positive changes (`"+2"`, `"-1"`, `"0"`).
    /// Returns `None` when not a numeric comparison (including missing values).
    pub fn format_delta(self) -> Option<String> {
        let delta = self.delta()?;
        if delta > 0 {
            Some(format!("+{delta}"))
        } else {
            Some(format!("{delta}"))
        }
    }
}

/// Aligned cell pair and computed difference for one column of a [`ComparedRow`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellDiff {
    pub column_id: String,
    pub current: Option<CellValue>,
    pub candidate: Option<CellValue>,
    pub change: CellChange,
}

impl CellDiff {
    pub fn is_changed(&self) -> bool {
        self.change.is_changed()
    }

    /// Displays the current cell value, or [`MISSING_DISPLAY`] (`"—"`) when absent.
    pub fn display_current(&self) -> String {
        match &self.current {
            Some(v) => v.to_string(),
            None => String::from(MISSING_DISPLAY),
        }
    }

    /// Displays the candidate cell value, or [`MISSING_DISPLAY`] (`"—"`) when absent.
    pub fn display_candidate(&self) -> String {
        match &self.candidate {
            Some(v) => v.to_string(),
            None => String::from(MISSING_DISPLAY),
        }
    }
}

/// Presence status of a row key across the current and candidate snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowStatus {
    Matched,
    Added,
    Removed,
}

/// One aligned row produced by [`TableComparison`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedRow {
    pub key: String,
    pub status: RowStatus,
    pub cells: Vec<CellDiff>,
    pub has_changes: bool,
}

impl ComparedRow {
    /// Looks up a cell diff by its [`ColumnSpec::id`].
    pub fn cell(&self, column_id: &str) -> Option<&CellDiff> {
        self.cells.iter().find(|cell| cell.column_id == column_id)
    }
}

/// Result of aligning and comparing two [`TableSnapshot`]s by stable row key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableComparison {
    columns: Vec<ColumnSpec>,
    rows: Vec<ComparedRow>,
}

impl TableComparison {
    /// Aligns `current` and `candidate` by the union of row keys, evaluates cell diffs
    /// according to `columns`, and sorts the output according to `sort`.
    pub fn compare(
        current: &TableSnapshot,
        candidate: &TableSnapshot,
        columns: &[ColumnSpec],
        sort: RowSortOrder,
    ) -> Self {
        let mut current_map: BTreeMap<&str, &TableRow> = BTreeMap::new();
        let mut current_order: Vec<&str> = Vec::with_capacity(current.rows.len());
        for row in &current.rows {
            if current_map.insert(row.key.as_str(), row).is_none() {
                current_order.push(row.key.as_str());
            }
        }

        let mut candidate_map: BTreeMap<&str, &TableRow> = BTreeMap::new();
        let mut candidate_order: Vec<&str> = Vec::with_capacity(candidate.rows.len());
        for row in &candidate.rows {
            if candidate_map.insert(row.key.as_str(), row).is_none() {
                candidate_order.push(row.key.as_str());
            }
        }

        let ordered_keys: Vec<&str> = match sort {
            RowSortOrder::PreserveCurrentThenAdded => {
                let mut keys = current_order;
                for key in candidate_order {
                    if !current_map.contains_key(key) {
                        keys.push(key);
                    }
                }
                keys
            }
            RowSortOrder::KeyAsc | RowSortOrder::ChangedFirst => {
                let mut union: BTreeSet<&str> = BTreeSet::new();
                union.extend(current_map.keys().copied());
                union.extend(candidate_map.keys().copied());
                union.into_iter().collect()
            }
        };

        let mut rows: Vec<ComparedRow> = Vec::with_capacity(ordered_keys.len());
        for key in ordered_keys {
            let cur_row = current_map.get(key).copied();
            let cand_row = candidate_map.get(key).copied();

            let status = match (cur_row, cand_row) {
                (Some(_), Some(_)) => RowStatus::Matched,
                (None, Some(_)) => RowStatus::Added,
                (Some(_), None) => RowStatus::Removed,
                (None, None) => unreachable!(),
            };

            let mut cells = Vec::with_capacity(columns.len());
            for col in columns {
                let cur_val = cur_row.and_then(|r| col.extract(r));
                let cand_val = cand_row.and_then(|r| col.extract(r));
                let change = diff_cell(cur_val.as_ref(), cand_val.as_ref(), col.compare);
                cells.push(CellDiff {
                    column_id: col.id.clone(),
                    current: cur_val,
                    candidate: cand_val,
                    change,
                });
            }

            let has_changes =
                status != RowStatus::Matched || cells.iter().any(CellDiff::is_changed);
            rows.push(ComparedRow {
                key: String::from(key),
                status,
                cells,
                has_changes,
            });
        }

        if sort == RowSortOrder::ChangedFirst {
            rows.sort_by(|a, b| {
                b.has_changes
                    .cmp(&a.has_changes)
                    .then_with(|| a.key.cmp(&b.key))
            });
        }

        Self {
            columns: columns.to_vec(),
            rows,
        }
    }

    /// Builds a single-snapshot table view (equivalent to comparing `snapshot` with itself).
    pub fn single(snapshot: &TableSnapshot, columns: &[ColumnSpec], sort: RowSortOrder) -> Self {
        Self::compare(snapshot, snapshot, columns, sort)
    }

    /// Infers columns automatically from the union of public field names across both snapshots.
    /// Useful as a fallback when no dedicated declarative table schema is registered.
    pub fn compare_auto(
        current: &TableSnapshot,
        candidate: &TableSnapshot,
        sort: RowSortOrder,
    ) -> Self {
        let mut field_names: BTreeSet<&str> = BTreeSet::new();
        for row in current.rows.iter().chain(candidate.rows.iter()) {
            for field in row.fields.keys() {
                field_names.insert(field.as_str());
            }
        }

        let mut columns = Vec::with_capacity(1 + field_names.len());
        columns.push(ColumnSpec::key("$key"));
        for field in field_names {
            columns.push(ColumnSpec::field(field, field));
        }

        Self::compare(current, candidate, &columns, sort)
    }

    pub fn columns(&self) -> &[ColumnSpec] {
        &self.columns
    }

    pub fn rows(&self) -> &[ComparedRow] {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Iterator of aligned row keys in display order, ready to pass to `ListState::sync_items`
    /// or `UiState::sync_tab_items`.
    pub fn row_keys(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().map(|row| row.key.as_str())
    }

    /// Returns the slice of aligned rows corresponding to a viewport `visible_range`, clamped safely.
    pub fn visible_rows(&self, range: Range<usize>) -> &[ComparedRow] {
        let start = range.start.min(self.rows.len());
        let end = range.end.min(self.rows.len()).max(start);
        &self.rows[start..end]
    }

    /// Finds an aligned row by its stable key.
    pub fn row(&self, key: &str) -> Option<&ComparedRow> {
        self.rows.iter().find(|row| row.key == key)
    }
}

fn diff_cell(
    current: Option<&CellValue>,
    candidate: Option<&CellValue>,
    direction: CompareDirection,
) -> CellChange {
    match (current, candidate) {
        (None, None) => CellChange::BothMissing,
        (None, Some(_)) => CellChange::Added,
        (Some(_), None) => CellChange::Removed,
        (Some(CellValue::Int(cur)), Some(CellValue::Int(cand)))
            if direction != CompareDirection::None =>
        {
            let delta = cand.saturating_sub(*cur);
            let trend = match (direction, delta.cmp(&0)) {
                (_, core::cmp::Ordering::Equal) => Trend::Neutral,
                (CompareDirection::HigherIsBetter, core::cmp::Ordering::Greater)
                | (CompareDirection::LowerIsBetter, core::cmp::Ordering::Less) => Trend::Better,
                (CompareDirection::HigherIsBetter, core::cmp::Ordering::Less)
                | (CompareDirection::LowerIsBetter, core::cmp::Ordering::Greater) => Trend::Worse,
                (CompareDirection::None, _) => unreachable!(),
            };
            CellChange::Numeric { delta, trend }
        }
        (Some(cur), Some(cand)) => {
            if cur == cand {
                CellChange::Unchanged
            } else {
                CellChange::Changed
            }
        }
    }
}
