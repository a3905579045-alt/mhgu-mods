//! Base stats, built-in weapon pages and registered panels share a page counter.
use super::*;
use crate::features;
use equipment_newtype_api::panel as region;
use extensions::WeaponView;

impl Panels {
    pub(in crate::menu::panels) fn stats_pages(&self, session: &Session) -> usize {
        self.snapshot(session)
            .and_then(|s| WeaponView::local(s, &self.extensions))
            .map_or(usize::from(self.native.is_some()), |view| {
                view.pages().1 + usize::from(!self.status_overview())
            })
    }

    pub(super) fn weapon_summary(
        &self,
        c: &mut Canvas,
        s: &Snapshot,
        position: u32,
        r: Rect,
    ) -> i32 {
        WeaponView::local(s, &self.extensions).map_or(r.1, |view| view.summary(c, position, r))
    }

    pub(super) fn weapon_page(&self, c: &mut Canvas, d: &Data, r: Rect) {
        let Some(view) = d
            .snapshot
            .and_then(|s| WeaponView::local(s, &self.extensions))
        else {
            return self.status(c, d, r, "");
        };
        let (pages, weapon_count) = view.pages();
        // The personal overview is already visible before X is pressed.
        let first = usize::from(!self.status_overview());
        let count = weapon_count + first;
        let page = self.stats_page.min(count.saturating_sub(1));
        let Rect(x, y, w, _) = r;
        let counter = if count > 1 {
            key_target(c, Rect(x + w - 105, y + 6, 93, 41), PAGE_KEYS);
            format!("< {}/{} >", page + 1, count)
        } else {
            String::new()
        };
        match page.checked_sub(first) {
            Some(n) => view.draw_page(&pages, c, r, n, &counter),
            None => self.status(c, d, r, &counter),
        }
    }
}

impl<'a> WeaponView<'a> {
    pub(super) fn pages(self) -> (features::Pages<'a>, usize) {
        let pages = features::Pages::new(self.weapon);
        let count = pages.len() + self.panels(region::PAGE).count();
        (pages, count)
    }

    pub(super) fn draw_page(
        self,
        pages: &features::Pages<'_>,
        c: &mut Canvas,
        r: Rect,
        n: usize,
        counter: &str,
    ) {
        let native = pages.len();
        if n < native {
            pages.draw(c, r, n, counter);
        } else if let Some(ext) = self.panels(region::PAGE).nth(n - native) {
            let body = page_body(c, r, &ext.title, counter);
            ext.draw(c, self, region::PAGE, body);
        }
    }

    pub(super) fn summary(self, c: &mut Canvas, position: u32, r: Rect) -> i32 {
        let Rect(x, _, w, h) = r;
        let mut y = features::summary(c, self.weapon, position, r);
        // One narrow line per position. Additional providers retain their own
        // full page even when there is no room in the shared summary.
        if let Some(ext) = self.panels(position).next() {
            ext.draw(c, self, position, Rect(x, y, w, h));
            y += h;
            rule(c, x, y, w);
        }
        y
    }
}
