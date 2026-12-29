//! Where the records and the lists of the tabs are after a save.
//!
//! Nothing here is called under the hub but [`Moves::missing`], [`Moves::list`] and
//! [`Moves::anchors`], which read no file.

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, Place, Query};
use bigjson_core::error::Error;
use bigjson_core::overlay::changes::Overlay;
use bigjson_core::path;
use bigjson_core::record::RecordId as Id;

use super::super::restore::shown_container;
use super::super::{File, Hub, View, convert, lock};
use super::Hinted;
use super::places::{Fate, Places};
use crate::protocol::{Anchor, ContainerPath, RecordId, ViewId};

/// Most ids that the views of one tab get together. A page has a few views, and each asks for
/// a thousand at most; this is for one that is not ours.
const TAB_IDS_MAX: usize = 50_000;

/// Everything that is known of the new places.
pub(super) struct Moves<'a> {
    pub old: &'a Arc<File>,
    overlay: &'a Arc<Overlay>,
    places: Places,
    /// Where the new records are.
    records: HashMap<Id, u64>,
    /// Where each list is now. `None`: it is gone.
    lists: HashMap<ContainerPath, Option<ContainerPath>>,
    /// The views, with the hint that was translated.
    views: HashMap<ViewId, (Hinted, Anchor)>,
}

/// What has to be looked for before the tabs can be told.
#[derive(Default)]
pub(super) struct Missing {
    lists: Vec<ContainerPath>,
    views: Vec<(Arc<View>, Hinted)>,
}

impl Missing {
    pub fn is_empty(&self) -> bool {
        self.lists.is_empty() && self.views.is_empty()
    }

    /// Reads the file.
    pub fn look_for(self, moves: &mut Moves<'_>) {
        for list in &self.lists {
            moves.look_for(list);
        }
        for (view, hinted) in self.views {
            moves.look_for_view(&view, hinted);
        }
    }
}

impl<'a> Moves<'a> {
    pub fn new(old: &'a Arc<File>, overlay: &'a Arc<Overlay>, places: Places) -> Self {
        Self {
            old,
            overlay,
            records: places.records().iter().copied().collect(),
            places,
            lists: HashMap::new(),
            views: HashMap::new(),
        }
    }

    /// What is not known yet of the views and the stages. The caller holds the hub.
    pub fn missing(&self, hub: &Hub) -> Missing {
        let lists = hub.trees.lists(self.old.id);
        let is_missing = |view: &&Arc<View>| {
            let known = self.views.get(&view.id);
            known.is_none_or(|(hinted, _)| *hinted != *lock(&view.hinted))
        };
        let views = hub.views_of(self.old).filter(is_missing);
        Missing {
            lists: lists
                .into_iter()
                .filter(|list| !self.lists.contains_key(list))
                .collect(),
            views: views
                .map(|view| (Arc::clone(view), lock(&view.hinted).clone()))
                .collect(),
        }
    }

    /// Where a list is now, as far as somebody has looked for it.
    pub fn list(&self, list: &ContainerPath) -> Option<ContainerPath> {
        self.lists.get(list).cloned().flatten()
    }

    /// All lists that somebody has looked for.
    pub fn into_lists(self) -> Vec<(ContainerPath, Option<ContainerPath>)> {
        self.lists.into_iter().collect()
    }

    /// Finds out where a list is. Reads the file.
    pub fn look_for(&mut self, list: &ContainerPath) {
        if !self.lists.contains_key(list) {
            let look = catch_unwind(AssertUnwindSafe(|| self.list_after(list)));
            let now = look.unwrap_or(Err(Error::Fault)).unwrap_or_else(|error| {
                // A session can name lists that the file does not have.
                tracing::debug!("Nobody knows where a list is after a save: {error}");
                None
            });
            self.lists.insert(list.clone(), now);
        }
    }

    fn list_after(&self, list: &ContainerPath) -> Result<Option<ContainerPath>, Error> {
        if list.0.is_empty() {
            return Ok(Some(list.clone()));
        }
        let Some(path) = convert::container_path(list) else {
            return Ok(None);
        };
        let path::ContainerPath::Inside { record, .. } = &path else {
            return Ok(Some(list.clone()));
        };
        let Fate::At(record) = self.places.of(*record) else {
            return Ok(None);
        };
        let never = Cancel::new();
        let now = self.overlay.path_after(&path, Some(record), &never)?;
        Ok(now.map(shown_container))
    }

    /// Finds out where a view is. Reads the file.
    fn look_for_view(&mut self, view: &View, hinted: Hinted) {
        let list = view.track.job().path().clone();
        self.look_for(&list);
        let mut anchor = Anchor {
            view: view.id,
            container: self.list(&list),
            anchor: None,
            ids: BTreeMap::new(),
        };
        if anchor.container.is_some() {
            for id in &hinted.keep {
                if let Some(now) = parsed(id).and_then(|old| self.place_of(old)) {
                    anchor.ids.insert(id.clone(), shown(now));
                }
            }
            let top = hinted.anchor.as_ref().and_then(parsed);
            anchor.anchor = top.and_then(|top| {
                let near = || self.beside(view, top);
                let near = catch_unwind(AssertUnwindSafe(near)).unwrap_or(Err(Error::Fault));
                near.unwrap_or_else(|error| {
                    tracing::debug!("A tab loses its place after a save: {error}");
                    None
                })
            });
        }
        self.views.insert(view.id, (hinted, anchor));
    }

    /// Where a record is that is still there.
    fn place_of(&self, old: Id) -> Option<u64> {
        match old {
            Id::File(start) => match self.places.of(start) {
                Fate::At(now) => Some(now),
                Fate::Gone(_) | Fate::Unknown => None,
            },
            Id::Inserted { .. } => self.records.get(&old).copied(),
        }
    }

    /// The new id of a record, or of the nearest one that is left: below it, else above.
    fn beside(&self, view: &View, old: Id) -> Result<Option<RecordId>, Error> {
        if let Some(now) = self.place_of(old) {
            return Ok(Some(shown(now)));
        }
        let start = match old {
            Id::File(start) => start,
            // It was taken back. It stood behind this one.
            Id::Inserted {
                after: Some(start), ..
            } => start,
            Id::Inserted { after: None, .. } => view.track.extent().span.start,
        };
        // All that go side by side are one change. What is beside that is left.
        let change = match self.places.of(start) {
            Fate::At(now) => return Ok(Some(shown(now))),
            Fate::Unknown => return Ok(None),
            Fate::Gone(change) => change,
        };
        let after = |id: &Id| match id {
            Id::Inserted { after, .. } => *after,
            Id::File(start) => Some(*start),
        };
        let left = |neighbour: Option<u64>| neighbour.and_then(|it| self.place_of(Id::File(it)));
        let news = self.places.records_of(&change);
        let below = news.iter().find(|(id, _)| after(id) >= Some(start));
        let above = news.iter().rev().find(|(id, _)| after(id) < Some(start));
        if let Some((_, now)) = below {
            return Ok(Some(shown(*now)));
        }
        // Without a record behind the change this gives the last one, which went with it.
        let next = Place::Offset(change.old.end);
        if let Some(now) = left(self.record(view, next, Direction::Forward, true)?) {
            return Ok(Some(shown(now)));
        }
        if let Some((_, now)) = above {
            return Ok(Some(shown(*now)));
        }
        let mut change = change;
        loop {
            // This is the first record that went, whatever went with it. Or it is an empty
            // line: when the last records go, the line end before them goes with them, and the
            // text that such a line has got stands right there.
            let first = Place::Offset(change.old.start);
            if let Some(now) = left(self.record(view, first, Direction::Forward, true)?) {
                return Ok(Some(shown(now)));
            }
            let Some(before) = self.record(view, first, Direction::Backward, false)? else {
                let is_whole = view.track.job().path().0.is_empty();
                let news = is_whole.then(|| self.places.record_before(change.new.start, None));
                return Ok(news.flatten().map(shown));
            };
            // Without its line end an empty line at the end is none. What went before it is
            // another change.
            change = match self.places.of(before) {
                Fate::At(now) => {
                    // New ones can stand behind it, before the empty line.
                    let news = self.places.record_before(change.new.start, Some(before));
                    return Ok(Some(shown(news.unwrap_or(now))));
                }
                Fate::Unknown => return Ok(None),
                Fate::Gone(change) => change,
            };
            if let Some((_, now)) = self.places.records_of(&change).last() {
                return Ok(Some(shown(*now)));
            }
        }
    }

    /// Where a neighbour starts in the old file.
    fn record(
        &self,
        view: &View,
        from: Place,
        direction: Direction,
        inclusive: bool,
    ) -> Result<Option<u64>, Error> {
        let query = Query {
            from,
            direction,
            count: 1,
            inclusive,
        };
        let found = view.track.records(&query, &Cancel::new())?;
        Ok(found.records.first().map(|record| record.start))
    }

    /// What each tab is told of its views. The caller holds the hub.
    pub fn anchors(&self, hub: &Hub) -> Vec<(u64, Vec<Anchor>)> {
        by_tab(hub.views_of(self.old).map(|view| {
            let known = self.views.get(&view.id);
            let is_newest = known.is_some_and(|(hinted, _)| *hinted == *lock(&view.hinted));
            let anchor = known.filter(|_| is_newest).map(|(_, anchor)| anchor);
            // Without a record, the page goes to the same share of the bytes.
            let anchor = anchor.cloned().unwrap_or_else(|| Anchor {
                view: view.id,
                container: self.list(view.track.job().path()),
                anchor: None,
                ids: BTreeMap::new(),
            });
            (view.tab, anchor)
        }))
    }
}

/// A view of a file that is not another one after the save.
pub(super) fn as_it_is(view: &View) -> Anchor {
    let hinted = lock(&view.hinted);
    let keep = hinted.keep.iter().filter(|id| parsed(id).is_some());
    Anchor {
        view: view.id,
        container: Some(view.track.job().path().clone()),
        anchor: hinted.anchor.clone().filter(|id| parsed(id).is_some()),
        ids: keep.map(|id| (id.clone(), id.clone())).collect(),
    }
}

/// The newest views come first: they are the ones that a page still knows when it has too many.
pub(super) fn by_tab(views: impl Iterator<Item = (u64, Anchor)>) -> Vec<(u64, Vec<Anchor>)> {
    let mut tabs: BTreeMap<u64, Vec<Anchor>> = BTreeMap::new();
    for (tab, anchor) in views {
        tabs.entry(tab).or_default().push(anchor);
    }
    for anchors in tabs.values_mut() {
        anchors.sort_by_key(|anchor| std::cmp::Reverse(anchor.view.0));
        let mut left = TAB_IDS_MAX;
        for anchor in anchors {
            match left.checked_sub(anchor.ids.len()) {
                Some(rest) => left = rest,
                None => anchor.ids.clear(),
            }
        }
    }
    tabs.into_iter().collect()
}

/// `None`: no record can have it. What a page sends can be any text.
fn parsed(id: &RecordId) -> Option<Id> {
    id.0.parse().ok()
}

fn shown(start: u64) -> RecordId {
    RecordId(Id::File(start).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_gets_so_many_ids() {
        let view = |view: u64, tab: u64, count: usize| {
            let ids = (0..count as u64).map(|id| (shown(id), shown(id)));
            let anchor = Anchor {
                view: ViewId(view),
                container: None,
                anchor: None,
                ids: ids.collect(),
            };
            (tab, anchor)
        };
        let most = TAB_IDS_MAX;
        let tabs = by_tab(
            [
                view(1, 1, 1),
                view(2, 1, most),
                view(3, 2, 1),
                view(4, 1, 1),
            ]
            .into_iter(),
        );
        let seen: Vec<_> = tabs
            .iter()
            .map(|(tab, anchors)| {
                let views = anchors.iter().map(|it| (it.view.0, it.ids.len()));
                (*tab, views.collect::<Vec<_>>())
            })
            .collect();
        // The newest first. One with too many has none, and those behind it can have room.
        assert_eq!(seen, [(1, vec![(4, 1), (2, 0), (1, 1)]), (2, vec![(3, 1)])]);
        let all = by_tab([view(1, 1, most)].into_iter());
        assert_eq!(all[0].1[0].ids.len(), most);
    }
}
