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
        let Some(view) = WeaponView::local(s, &self.extensions) else {
            return r.1;
        };
        let Rect(x, _, w, h) = r;
        let top = view.summary(c, position, r);
        if !matches!(position, region::DETAIL | region::TREE) || self.stats {
            return top;
        }
        let Some((y, title)) =
            features::ranged_summary(c, view.weapon, Rect(x, top, w, h), position == region::TREE)
        else {
            return top;
        };
        if matches!(self.view(), Actions | BoxMenu | Traits(_)) {
            return y;
        }
        let key = if self.view() == Equipment && !self.current.on_right {
            "←"
        } else {
            "X →"
        };
        ranged_link(c, Rect(x, y + 3, w, 31), key, &title, DIRECT_RANGED);
        y + 37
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

pub(super) fn ranged_link(
    c: &mut Canvas,
    r @ Rect(x, y, w, h): Rect,
    hint: &str,
    title: &str,
    key: u32,
) {
    c.gradient(r, 0xe019332c, 0xc0111f1a);
    c.border(r, 0x906ed6bc, 1.);
    c.label(Rect(x + 2, y, 43, h), 16, MINT, Center, hint);
    c.fill(Rect(x + 46, y + 6, 1, h - 12), 0x906ed6bc);
    c.label(Rect(x + 55, y, w - 62, h), 17, MINT, Left, title);
    key_target(c, r, key);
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
