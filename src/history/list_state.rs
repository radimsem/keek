use chrono::NaiveDate;

use super::present::day_heading;
use super::{HistoryEntry, HistoryVerdict, Record, Scan, older_start, window_start};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerdictFilter {
    All,
    Only(HistoryVerdict),
}

impl VerdictFilter {
    pub const CHIPS: [Self; 5] = [
        Self::All,
        Self::Only(HistoryVerdict::Pass),
        Self::Only(HistoryVerdict::NeedsFixes),
        Self::Only(HistoryVerdict::PartlyVerified),
        Self::Only(HistoryVerdict::Incomplete),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Only(verdict) => verdict.label(),
        }
    }
}

pub struct DayGroup {
    pub heading: String,
    /// Indices into the unfiltered entry list.
    pub rows: Vec<usize>,
}

pub struct ListState {
    entries: Vec<HistoryEntry>,
    filter: VerdictFilter,
    query: String,
    selected: Option<usize>,
    since: NaiveDate,
    today: NaiveDate,
    has_older: bool,
}

impl ListState {
    /// Takes a scan for the initial window, newest first.
    pub fn new(scan: Scan, today: NaiveDate) -> Self {
        let selected = (!scan.entries.is_empty()).then_some(0);
        Self {
            entries: scan.entries,
            filter: VerdictFilter::All,
            query: String::new(),
            selected,
            since: window_start(today),
            today,
            has_older: scan.has_older,
        }
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    pub fn set_filter(&mut self, filter: VerdictFilter) {
        self.filter = filter;
        self.keep_visible_selection();
    }

    pub fn set_query(&mut self, query: &str) {
        self.query = query.trim().to_lowercase();
        self.keep_visible_selection();
    }

    pub fn select(&mut self, index: usize) {
        if self
            .entries
            .get(index)
            .is_some_and(|entry| self.visible(entry))
        {
            self.selected = Some(index);
        }
    }

    pub fn selected(&self) -> Option<&HistoryEntry> {
        self.selected.and_then(|index| self.entries.get(index))
    }

    pub fn groups(&self) -> Vec<DayGroup> {
        let mut groups: Vec<DayGroup> = Vec::new();
        let mut previous_date = None;
        for (index, entry) in self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.visible(entry))
        {
            if let Some(group) = groups.last_mut()
                && previous_date == Some(entry.date)
            {
                group.rows.push(index);
            } else {
                groups.push(DayGroup {
                    heading: day_heading(entry.date, self.today),
                    rows: vec![index],
                });
                previous_date = Some(entry.date);
            }
        }
        groups
    }

    /// The wider scan includes dates already loaded. Append only the newly covered days.
    pub fn add_older(&mut self, older: Scan) {
        let since = self.since;
        self.entries
            .extend(older.entries.into_iter().filter(|entry| entry.date < since));
        self.since = older_start(since);
        self.has_older = older.has_older;
        self.keep_visible_selection();
    }

    pub fn since(&self) -> NaiveDate {
        self.since
    }

    pub fn has_older(&self) -> bool {
        self.has_older
    }

    fn keep_visible_selection(&mut self) {
        if !self.selected().is_some_and(|entry| self.visible(entry)) {
            self.selected = self.entries.iter().position(|entry| self.visible(entry));
        }
    }

    fn visible(&self, entry: &HistoryEntry) -> bool {
        if let VerdictFilter::Only(verdict) = self.filter
            && entry.verdict != verdict
        {
            return false;
        }
        let matches = |text: &str| text.to_lowercase().contains(&self.query);
        if self.query.is_empty() || matches(&entry.project) {
            return true;
        }
        match &entry.record {
            Record::Full { close, .. } => {
                close.revision.branch.as_deref().is_some_and(matches)
                    || close.checks.iter().any(|check| matches(&check.text))
            }
            Record::NamesOnly | Record::Unreadable { .. } => false,
        }
    }
}
