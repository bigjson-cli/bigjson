//! The trees of stages (design spec, section 8b): what may be in one, and the trees of
//! all open files. They live in the hub, because all tabs share them.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bigjson_core::limits::{
    STAGE_DEPTH_MAX, STAGE_NAME_MAX_CHARS, STAGE_TEXTS_MAX_BYTES, STAGES_MAX,
};

use crate::failure::Failure;
use crate::protocol::{
    ContainerPath, ErrorCode, FileId, SessionPlace, SessionStage, SessionView, Stage, StageChange,
    StageId,
};

/// Most lists of a file that have stages at the same time. A session keeps at most 20 of
/// them, and each can have 1 MiB of filters.
const TREES_MAX: usize = 100;

/// Most lists of a file of which it is known which ids were given there, also when they have
/// no stages any more.
const LISTS_MAX: usize = 10_000;

/// The tree of a container.
#[derive(Clone, Default)]
struct StageTree {
    /// In the order in which they were made, so a parent stands before its children. A save
    /// takes them along under the lock of the hub, without a copy.
    stages: Arc<Vec<Stage>>,
    /// The highest id that was ever given in it. No id is given twice, because the pages
    /// know places and counts by it.
    last: u32,
}

/// The trees of the open files.
#[derive(Default)]
pub(crate) struct Trees {
    files: HashMap<FileId, FileTrees>,
}

#[derive(Default)]
struct FileTrees {
    /// Also those that are empty now.
    trees: HashMap<ContainerPath, StageTree>,
    /// What is not in `trees` has none, whatever a session says: its lists are others now.
    is_all_known: bool,
    /// The trees that the state of the session has are here, so it need not be read for the
    /// other lists. It is set back when a save brings one that is not known here.
    is_state_read: Cell<bool>,
}

/// What became of a change.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Changed {
    /// After `add`: the stage that was added, or was there already.
    pub stage: Option<StageId>,
    /// `false`: the tree is as before, so nobody has to hear of it.
    pub is_changed: bool,
}

/// The trees of the open files at one moment, by the path of the file as it is shown.
#[derive(Default)]
pub(crate) struct KnownTrees {
    trees: HashMap<(String, ContainerPath), Arc<Vec<Stage>>>,
    /// Files of which every tree is in `trees`.
    whole: HashSet<String>,
}

impl StageTree {
    fn of(stages: Vec<Stage>) -> Self {
        let last = stages.iter().map(|stage| stage.id.0).max();
        Self {
            stages: Arc::new(stages),
            last: last.unwrap_or_default(),
        }
    }

    fn change(&mut self, change: StageChange) -> Result<Changed, Failure> {
        let is_changed = match change {
            StageChange::Add { parent, text, rest } => return self.add(parent, &text, rest),
            StageChange::Edit { stage, text } => self.edit(stage, &text)?,
            StageChange::Rename { stage, name } => self.rename(stage, name.as_deref())?,
            StageChange::Delete { stage } => self.delete(stage)?,
        };
        Ok(Changed {
            stage: None,
            is_changed,
        })
    }

    fn add(&mut self, parent: Option<StageId>, text: &str, rest: bool) -> Result<Changed, Failure> {
        let text = filter_of(text)?;
        // One that is no longer there has nothing below it.
        let depth = parent.map_or(Ok(0), |parent| self.depth_of(parent))?;
        let is_same =
            |stage: &&Stage| stage.parent == parent && stage.rest == rest && stage.text == text;
        if let Some(there) = self.stages.iter().find(is_same) {
            return Ok(Changed {
                stage: Some(there.id),
                is_changed: false,
            });
        }
        if depth >= STAGE_DEPTH_MAX {
            return Err(refused(format!(
                "A chain has at most {STAGE_DEPTH_MAX} stages"
            )));
        }
        if self.stages.len() >= STAGES_MAX {
            return Err(refused(format!(
                "A list has at most {STAGES_MAX} stages. Delete some first."
            )));
        }
        self.have_room_for(self.bytes() + text.len())?;
        // Only a state of somebody else has such an id.
        let last = self.last.checked_add(1).ok_or_else(|| {
            refused("This list cannot have more stages. Close the file and open it again.")
        })?;
        self.last = last;
        let id = StageId(last);
        Arc::make_mut(&mut self.stages).push(Stage {
            id,
            parent,
            name: None,
            text: text.to_owned(),
            rest,
        });
        Ok(Changed {
            stage: Some(id),
            is_changed: true,
        })
    }

    /// Gives the stage and its counterpart another filter.
    fn edit(&mut self, id: StageId, text: &str) -> Result<bool, Failure> {
        let text = filter_of(text)?;
        let Stage {
            parent, text: old, ..
        } = self.stage(id)?.clone();
        if old == text {
            return Ok(false);
        }
        let beside = |stage: &&Stage| stage.parent == parent;
        if self.stages.iter().filter(beside).any(|it| it.text == text) {
            return Err(refused("There is a stage with this filter already"));
        }
        // A parent has at most two with one filter: a stage and its rest.
        let is_meant = |stage: &Stage| stage.parent == parent && stage.text == old;
        let count = self.stages.iter().filter(|stage| is_meant(stage)).count();
        self.have_room_for(self.bytes() - count * old.len() + count * text.len())?;
        for stage in Arc::make_mut(&mut self.stages) {
            if is_meant(stage) {
                text.clone_into(&mut stage.text);
            }
        }
        Ok(true)
    }

    fn rename(&mut self, id: StageId, name: Option<&str>) -> Result<bool, Failure> {
        let old = &self.stage(id)?.name;
        let name = match name {
            Some(name) if !name.trim().is_empty() => Some(checked_name(name)?),
            _ => None,
        };
        if *old == name {
            return Ok(false);
        }
        let length = |name: &Option<String>| name.as_ref().map_or(0, String::len);
        self.have_room_for(self.bytes() - length(old) + length(&name))?;
        let stages = Arc::make_mut(&mut self.stages).iter_mut();
        for stage in stages.filter(|stage| stage.id == id) {
            stage.name.clone_from(&name);
        }
        Ok(true)
    }

    fn delete(&mut self, id: StageId) -> Result<bool, Failure> {
        self.stage(id)?;
        let mut gone = HashSet::from([id]);
        Arc::make_mut(&mut self.stages).retain(|stage| {
            // Its parent was seen before it.
            let goes = stage.id == id || stage.parent.is_some_and(|it| gone.contains(&it));
            if goes {
                gone.insert(stage.id);
            }
            !goes
        });
        Ok(true)
    }

    fn stage(&self, id: StageId) -> Result<&Stage, Failure> {
        let stage = self.stages.iter().find(|stage| stage.id == id);
        stage.ok_or_else(|| refused("This stage is no longer there"))
    }

    /// How many stages the chain down to this one has.
    fn depth_of(&self, id: StageId) -> Result<usize, Failure> {
        let mut depth = 1;
        let mut stage = self.stage(id)?;
        // A parent stands before its children, so this ends.
        while let Some(parent) = stage.parent {
            stage = self.stage(parent)?;
            depth += 1;
        }
        Ok(depth)
    }

    /// What its filters and names take.
    fn bytes(&self) -> usize {
        self.stages.iter().map(bytes_of).sum()
    }

    /// Deleting is always possible, so only what makes it larger is refused.
    fn have_room_for(&self, bytes: usize) -> Result<(), Failure> {
        if bytes as u64 > STAGE_TEXTS_MAX_BYTES && bytes > self.bytes() {
            return Err(refused(
                "The filters of these stages are too long together. Delete some stages first.",
            ));
        }
        Ok(())
    }
}

fn bytes_of(stage: &Stage) -> usize {
    stage.text.len() + stage.name.as_ref().map_or(0, String::len)
}

fn refused(message: impl Into<String>) -> Failure {
    Failure::new(ErrorCode::StageRefused, message)
}

/// A blank of the language of conditions, as in `session/filter.rs`: the byte-order mark is
/// one, and "next line" is not.
fn is_space(character: char) -> bool {
    (character.is_whitespace() && character != '\u{85}') || character == '\u{feff}'
}

/// The filter of a stage as it is kept: without the blanks around it.
///
/// # Errors
///
/// `filter`: there is nothing else.
pub(crate) fn filter_of(text: &str) -> Result<&str, Failure> {
    let text = text.trim_matches(is_space);
    if text.is_empty() {
        return Err(Failure::new(ErrorCode::Filter, "A stage needs a filter"));
    }
    Ok(text)
}

/// The name of a stage without the white space around it. Unlike that of a session, it may
/// have a `/`: a filter can be a good name.
fn checked_name(name: &str) -> Result<String, Failure> {
    let name = name.trim();
    // Counted only as far as needed: the text can come from a page.
    let count = name.chars().take(STAGE_NAME_MAX_CHARS + 1).count();
    if (1..=STAGE_NAME_MAX_CHARS).contains(&count) && !name.contains(char::is_control) {
        return Ok(name.to_owned());
    }
    let message = format!("A name has 1 to {STAGE_NAME_MAX_CHARS} characters");
    Err(Failure::new(ErrorCode::BadName, message))
}

impl Trees {
    /// `None`: nobody has asked for it yet, so a session can still know one.
    pub fn get(&self, file: FileId, container: &ContainerPath) -> Option<&[Stage]> {
        let file = self.files.get(&file)?;
        let tree = file.trees.get(container).map(|tree| &tree.stages[..]);
        tree.or(file.is_all_known.then_some(&[]))
    }

    /// Takes the tree that the open session knows, unless one is known here. The state of a
    /// session has only sound ones.
    pub fn begin(&mut self, file: FileId, container: &ContainerPath, known: Vec<Stage>) {
        let file = self.files.entry(file).or_default();
        if !file.is_all_known && !file.trees.contains_key(container) {
            file.trees.insert(container.clone(), StageTree::of(known));
        }
    }

    /// Whether the state of the session has nothing more to say of this list.
    pub fn is_known(&self, file: FileId, container: &ContainerPath) -> bool {
        let is_read = |file: &FileTrees| file.is_state_read.get();
        self.get(file, container).is_some() || self.files.get(&file).is_some_and(is_read)
    }

    /// `begin` was called for every tree that the state has for this file.
    pub fn is_state_read(&mut self, file: FileId) {
        self.files.entry(file).or_default().is_state_read.set(true);
    }

    /// Does one step. A failed one changes nothing. Nobody looks here whether the file has
    /// such a list.
    ///
    /// # Errors
    ///
    /// `stage_refused`, `bad_name`, and `filter` for a blank text. Nobody looks here whether
    /// a filter parses.
    pub fn change(
        &mut self,
        file: FileId,
        container: &ContainerPath,
        change: StageChange,
    ) -> Result<Changed, Failure> {
        let known = self.files.get(&file).map(|file| &file.trees);
        let old = known.and_then(|trees| trees.get(container));
        // It shares its stages with the old one until it changes them.
        let mut tree = old.cloned().unwrap_or_default();
        if tree.stages.is_empty() && matches!(change, StageChange::Add { .. }) {
            let trees = || known.into_iter().flat_map(HashMap::values);
            if trees().filter(|tree| !tree.stages.is_empty()).count() >= TREES_MAX {
                return Err(refused(format!(
                    "A file has at most {TREES_MAX} lists with stages. Delete the stages of \
                     some first."
                )));
            }
            if old.is_none() && trees().count() >= LISTS_MAX {
                return Err(refused(
                    "This file cannot have stages in more lists. Close it and open it again.",
                ));
            }
        }
        let changed = tree.change(change)?;
        // Only what has worked leaves something behind.
        let trees = &mut self.files.entry(file).or_default().trees;
        trees.insert(container.clone(), tree);
        Ok(changed)
    }

    /// Puts a tree there as if it had been made there, also for the tests of other modules.
    #[cfg(test)]
    pub fn put(&mut self, file: FileId, container: &ContainerPath, stages: Vec<Stage>) {
        let file = self.files.entry(file).or_default();
        file.trees.insert(container.clone(), StageTree::of(stages));
    }

    /// Of how many lists something is known here.
    #[cfg(test)]
    pub fn lists_of(&self, file: FileId) -> usize {
        self.files.get(&file).map_or(0, |file| file.trees.len())
    }

    /// The file is closed.
    pub fn forget(&mut self, file: FileId) {
        self.files.remove(&file);
    }

    /// The file was read again as the other kind: it has no stages, and none come back
    /// from the session or from a tab that has not heard of it yet.
    pub fn clear(&mut self, file: FileId) {
        let trees = FileTrees {
            trees: HashMap::new(),
            is_all_known: true,
            ..FileTrees::default()
        };
        self.files.insert(file, trees);
    }

    /// The file was read again: `to` says where a container is now, `None` when it is
    /// gone. Its tree goes along, or goes. At the old path there is an empty one then.
    pub fn follow(&mut self, file: FileId, to: impl Fn(&ContainerPath) -> Option<ContainerPath>) {
        let Some(file) = self.files.get_mut(&file) else {
            return;
        };
        let old = std::mem::take(&mut file.trees);
        let paths: Vec<_> = old.keys().cloned().collect();
        for (path, tree) in old {
            if let Some(path) = to(&path) {
                file.trees.insert(path, tree);
            }
        }
        for path in paths {
            file.trees.entry(path).or_default();
        }
    }

    /// Every tree of this file is known here now: what is not has none.
    pub fn is_all_known(&mut self, file: FileId) {
        let file = self.files.entry(file).or_default();
        file.is_all_known = true;
        // One in which no id was given says nothing more than that. Without this, each
        // reload would leave the paths of before.
        file.trees.retain(|_, tree| tree.last > 0);
    }

    /// Puts the trees that are here into the places that a tab names, and gives them all.
    /// Of the stages of the tab only the places count. No place is added.
    pub fn fill(&self, view: &mut SessionView, open: &HashMap<String, FileId>) -> KnownTrees {
        let mut known = KnownTrees::default();
        for (path, id) in open {
            let Some(file) = self.files.get(id) else {
                continue;
            };
            let trees = file.trees.iter();
            known.trees.extend(trees.map(|(container, tree)| {
                let list = (path.clone(), container.clone());
                (list, Arc::clone(&tree.stages))
            }));
            if file.is_all_known {
                known.whole.insert(path.clone());
            }
        }
        for place in &mut view.places {
            // The state gets a tree that is not known here: it has to be asked again.
            if !place.stages.is_empty()
                && let Some(id) = open.get(&place.file)
                && self.get(*id, &place.container).is_none()
                && let Some(file) = self.files.get(id)
            {
                file.is_state_read.set(false);
            }
            known.put_into(place);
        }
        known
    }
}

impl KnownTrees {
    /// These, for the tests of other modules.
    #[cfg(test)]
    pub fn of(trees: impl IntoIterator<Item = ((String, ContainerPath), Vec<Stage>)>) -> Self {
        Self {
            trees: trees
                .into_iter()
                .map(|(list, tree)| (list, Arc::new(tree)))
                .collect(),
            whole: HashSet::new(),
        }
    }

    /// Gives a place the tree from here, with the anchors that it has. A place whose tree
    /// is not known here stays as it is.
    pub fn put_into(&self, place: &mut SessionPlace) {
        let tree = match self
            .trees
            .get(&(place.file.clone(), place.container.clone()))
        {
            Some(tree) => &tree[..],
            None if self.whole.contains(&place.file) => &[],
            None => return,
        };
        let left = std::mem::take(&mut place.stages).into_iter();
        let mut left: HashMap<_, _> = left
            .map(|stage| (stage.id, (stage.anchor, stage.fraction)))
            .collect();
        let stages = tree.iter().cloned().map(|stage| {
            let (anchor, fraction) = left.remove(&stage.id).unwrap_or((None, 0.0));
            let Stage {
                id,
                parent,
                name,
                text,
                rest,
            } = stage;
            SessionStage {
                id,
                parent,
                name,
                text,
                rest,
                anchor,
                fraction,
            }
        });
        place.stages = stages.collect();
        keep_shown(place);
    }

    /// The lists that have stages, with the path of their file.
    pub fn lists(&self) -> impl Iterator<Item = &(String, ContainerPath)> {
        let trees = self.trees.iter();
        trees
            .filter(|(_, tree)| !tree.is_empty())
            .map(|(list, _)| list)
    }

    /// Adds a place for each tree that has none, behind the other places of its file. The
    /// first place of a file is the one that it shows: without any, that is the file itself.
    pub fn add_missing(&self, places: &mut Vec<SessionPlace>) {
        let mut there: HashSet<_> = places
            .iter()
            .map(|place| (place.file.clone(), place.container.clone()))
            .collect();
        let mut files: HashSet<_> = there.iter().map(|(file, _)| file.clone()).collect();
        // In a firm order: with too many of them, the last ones have no room.
        let mut lists: Vec<_> = self.lists().collect();
        lists.sort_by_cached_key(|(file, list)| {
            let list = serde_json::to_string(list).unwrap_or_default();
            (file.clone(), list)
        });
        for list in lists {
            let itself = (list.0.clone(), ContainerPath(Vec::new()));
            let first = files.insert(list.0.clone()).then_some(&itself);
            for (file, container) in first.into_iter().chain([list]) {
                if !there.insert((file.clone(), container.clone())) {
                    continue;
                }
                let mut place = SessionPlace {
                    file: file.clone(),
                    container: container.clone(),
                    filter: None,
                    query: None,
                    anchor: None,
                    fraction: 0.0,
                    stages: Vec::new(),
                    stage: None,
                };
                self.put_into(&mut place);
                places.push(place);
            }
        }
    }

    /// The session has another path for these files: from the one here to that one.
    pub fn rename(&mut self, names: &HashMap<String, String>) {
        let trees = std::mem::take(&mut self.trees).into_iter();
        let new = |path: String| names.get(&path).cloned().unwrap_or(path);
        self.trees = trees
            .map(|((file, at), tree)| ((new(file), at), tree))
            .collect();
        self.whole = std::mem::take(&mut self.whole)
            .into_iter()
            .map(new)
            .collect();
    }
}

/// Takes out the stage on the screen when it is not in the tree.
fn keep_shown(place: &mut SessionPlace) {
    let stages = &place.stages;
    let shown = place.stage.take();
    place.stage = shown.filter(|shown| stages.iter().any(|stage| stage.id == *shown));
}

/// Takes out of a place what no tree can have. A state can come from anybody, and the tree
/// of a message from a page that is behind.
///
/// Out go a stage without an id of its own, one whose parent does not stand before it, one
/// that is too deep, one that is there twice, one without a filter, and what has no room;
/// and with each of them all below it. A bad name goes, and its stage stays.
pub(crate) fn make_sound(place: &mut SessionPlace) {
    /// The filters below a parent, without a copy to look for one.
    type Filters = HashMap<(Option<StageId>, bool), HashSet<String>>;
    let mut filters = Filters::new();
    let mut depths: HashMap<StageId, usize> = HashMap::new();
    let mut bytes = 0;
    place.stages.retain_mut(|stage| {
        let above = match stage.parent {
            None => Some(0),
            Some(parent) => depths.get(&parent).copied(),
        };
        let Some(above) = above.filter(|above| *above < STAGE_DEPTH_MAX) else {
            return false;
        };
        let Ok(text) = filter_of(&stage.text) else {
            return false;
        };
        let beside = filters.entry((stage.parent, stage.rest)).or_default();
        if stage.id.0 == 0 || depths.contains_key(&stage.id) || beside.contains(text) {
            return false;
        }
        if let Some(name) = stage.name.take() {
            stage.name = checked_name(&name).ok();
        }
        // Also what does not fit: so nothing that comes after it stays.
        bytes += text.len() + stage.name.as_ref().map_or(0, String::len);
        if depths.len() >= STAGES_MAX || bytes as u64 > STAGE_TEXTS_MAX_BYTES {
            return false;
        }
        beside.insert(text.to_owned());
        if text.len() < stage.text.len() {
            stage.text = text.to_owned();
        }
        depths.insert(stage.id, above + 1);
        true
    });
    keep_shown(place);
}

#[cfg(test)]
mod tests;
