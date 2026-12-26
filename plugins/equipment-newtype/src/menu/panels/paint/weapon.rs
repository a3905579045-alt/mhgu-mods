//! Base stats, built-in weapon pages and registered panels share a page counter.
use super::*;
use crate::features;
use equipment_newtype_api::panel as region;

impl Panels {
    fn weapon_pages<'a>(&self, s: &'a Snapshot) -> (features::Pages<'a>, usize) {
        let pages = features::Pages::new(&s.weapon);
        // The personal overview is already page zero before X is pressed.
        let total = usize::from(!self.status_overview())
            + pages.len()
            + self.panels_for(s, region::PAGE).count();
        (pages, total)
    }

    pub(in crate::menu::panels) fn stats_pages(&self, session: &Session) -> usize {
        self.snapshot(session)
            .map_or(usize::from(self.native.is_some()), |s| {
                self.weapon_pages(s).1
            })
    }

    pub(super) fn weapon_summary(
        &self,
        c: &mut Canvas,
        s: &Snapshot,
        position: u32,
        r: Rect,
    ) -> i32 {
        let Rect(x, _, w, h) = r;
        let mut y = features::summary(c, &s.weapon, position, r);
        // One narrow line per position. Additional providers retain their own
        // full page even when there is no room in the shared summary.
        if let Some(ext) = self.panels_for(s, position).next() {
            ext.draw(c, s, position, Rect(x, y, w, h));
            y += h;
            rule(c, x, y, w);
        }
        y
    }

    pub(super) fn weapon_page(&self, c: &mut Canvas, d: &Data, r: Rect) {
        let Some(s) = d.snapshot else {
            return self.status(c, d, r, "");
        };
        let (pages, count) = self.weapon_pages(s);
        let page = self.stats_page.min(count.saturating_sub(1));
        let Rect(x, y, w, _) = r;
        let counter = if count > 1 {
            key_target(c, Rect(x + w - 105, y + 6, 93, 41), PAGE_KEYS);
            format!("< {}/{} >", page + 1, count)
        } else {
            String::new()
        };
        let Some(n) = page.checked_sub(usize::from(!self.status_overview())) else {
            return self.status(c, d, r, &counter);
        };
        let native = pages.len();
        if n < native {
            pages.draw(c, r, n, &counter);
        } else if let Some(ext) = self.panels_for(s, region::PAGE).nth(n - native) {
            let body = page_body(c, r, &ext.title, &counter);
            ext.draw(c, s, region::PAGE, body);
        }
    }
}
