//! The trees of stages (design spec, section 8b): what may be in one, and the trees of
//! all open files. They live in the hub, because all tabs share them.

use std::collections::{HashMap, HashSet};

use crate::failure::Failure;
use crate::protocol::{
    ContainerPath, FileId, SessionPlace, SessionView, Stage, StageChange, StageId,
};

/// The tree of a container.
#[derive(Clone, Default)]
#[cfg_attr(not(test), expect(dead_code, reason = "the requests read it"))]
pub(crate) struct StageTree {
    stages: Vec<Stage>,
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
}

/// What became of a change.
#[expect(dead_code, reason = "the requests change trees")]
pub(crate) struct Changed {
    /// After `add`: the stage that was added, or was there already.
    pub stage: Option<StageId>,
    /// `false`: the tree is as before, so nobody has to hear of it.
    pub is_changed: bool,
}

/// The trees of the open files at one moment, by the path of the file as it is shown.
#[derive(Default)]
pub(crate) struct KnownTrees {
    trees: HashMap<(String, ContainerPath), Vec<Stage>>,
    /// Files of which every tree is in `trees`.
    whole: HashSet<String>,
}

impl Trees {
    /// `None`: nobody has asked for it yet, so a session can still know one.
    #[cfg_attr(not(test), expect(dead_code, reason = "the requests ask for it"))]
    pub fn get(&self, file: FileId, container: &ContainerPath) -> Option<&[Stage]> {
        let file = self.files.get(&file)?;
        let tree = file.trees.get(container).map(|tree| &tree.stages[..]);
        tree.or(file.is_all_known.then_some(&[]))
    }

    /// Takes the tree that the open session knows, unless one is known here.
    pub fn begin(&mut self, _file: FileId, _container: &ContainerPath, _known: Vec<Stage>) {}

    /// Does one step. A failed one changes nothing.
    ///
    /// # Errors
    ///
    /// `stage_refused`, and `bad_name`.
    #[expect(dead_code, reason = "the requests change trees")]
    pub fn change(
        &mut self,
        _file: FileId,
        _container: &ContainerPath,
        _change: StageChange,
    ) -> Result<Changed, Failure> {
        Err(Failure::not_yet())
    }

    /// Puts a tree there as if it had been made there, also for the tests of other modules.
    #[cfg(test)]
    pub fn put(&mut self, file: FileId, container: &ContainerPath, stages: Vec<Stage>) {
        let last = stages.iter().map(|stage| stage.id.0).max();
        let tree = StageTree {
            stages,
            last: last.unwrap_or_default(),
        };
        let file = self.files.entry(file).or_default();
        file.trees.insert(container.clone(), tree);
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
        self.files.entry(file).or_default().is_all_known = true;
    }

    /// Puts the trees that are here into the places that a tab names, and gives them all.
    /// Of the stages of the tab only the places count. No place is added.
    pub fn fill(&self, _view: &mut SessionView, _open: &HashMap<String, FileId>) -> KnownTrees {
        KnownTrees::default()
    }
}

impl KnownTrees {
    /// These, for the tests of other modules.
    #[cfg(test)]
    pub fn of(trees: impl IntoIterator<Item = ((String, ContainerPath), Vec<Stage>)>) -> Self {
        Self {
            trees: trees.into_iter().collect(),
            whole: HashSet::new(),
        }
    }

    /// Gives a place the tree from here, with the anchors that it has. A place whose tree
    /// is not known here stays as it is.
    pub fn put_into(&self, _place: &mut SessionPlace) {}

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

/// Takes out of a place what no tree can have: see the rules under "Decided in the plan".
pub(crate) fn make_sound(_place: &mut SessionPlace) {}

#[cfg(test)]
mod tests;
