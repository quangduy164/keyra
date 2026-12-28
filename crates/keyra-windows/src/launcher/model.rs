use super::*;

impl Model {
    pub(super) fn footer_y(&self) -> i32 {
        let rows = if self.rows.is_empty() {
            2
        } else {
            self.rows.len().min(ROWS)
        };
        LIST_Y + rows as i32 * ROW_H
    }

    pub(super) fn filter(&mut self, reset: bool) {
        let old = if reset {
            None
        } else {
            self.rows.get(self.selected)
        };
        let next = search::rank(
            if self.files_only { &[] } else { &self.apps },
            &self.files,
            &self.query,
            &self.usage,
        );
        self.selected = old
            .and_then(|entry| next.iter().position(|r| r == entry))
            .unwrap_or(0);
        self.rows = next;
        self.scroll();
    }
    pub(super) fn catalog(&mut self, update: Vec<Item>, visible: bool) {
        self.loaded = true;
        self.catalog_error = update.is_empty();
        if !self.catalog_error {
            self.apps = update;
            if visible {
                self.filter(false);
            }
        }
    }
    pub(super) fn scroll(&mut self) {
        self.top = self
            .top
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(ROWS));
    }
    pub(super) fn step(&mut self, down: bool) {
        if self.rows.is_empty() {
            return;
        }
        let n = self.rows.len();
        self.selected = if down {
            (self.selected + 1) % n
        } else {
            (self.selected + n - 1) % n
        };
        self.scroll();
    }
}
