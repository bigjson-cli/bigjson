use super::*;
use crate::protocol::PathStep;

const FILE: FileId = FileId(1);

/// A list of a document, by its name.
fn list(name: &str) -> ContainerPath {
    ContainerPath(vec![
        PathStep::Key("0".to_owned()),
        PathStep::Key(name.to_owned()),
    ])
}

fn stage(id: u32, text: &str) -> Stage {
    Stage {
        id: StageId(id),
        parent: None,
        name: None,
        text: text.to_owned(),
        rest: false,
    }
}

#[test]
fn a_tree_goes_with_its_list() {
    let mut trees = Trees::default();
    for (name, id) in [("a", 1), ("b", 2), ("gone", 3), ("stays", 4)] {
        trees.put(FILE, &list(name), vec![stage(id, name)]);
    }
    // One that was emptied remembers the ids that it has given.
    let emptied = trees.files.get_mut(&FILE).expect("the file");
    let tree = StageTree {
        stages: Vec::new(),
        last: 9,
    };
    emptied.trees.insert(list("emptied"), tree);
    // `a` is where `b` was, and `b` somewhere new.
    trees.follow(FILE, |path| {
        let [_, PathStep::Key(name)] = &path.0[..] else {
            panic!("another list: {path:?}");
        };
        match &**name {
            "a" => Some(list("b")),
            "b" => Some(list("c")),
            "gone" => None,
            "emptied" => Some(list("moved")),
            _ => Some(path.clone()),
        }
    });
    for (name, stages) in [
        ("a", vec![]),
        ("b", vec![stage(1, "a")]),
        ("c", vec![stage(2, "b")]),
        ("gone", vec![]),
        ("stays", vec![stage(4, "stays")]),
        ("emptied", vec![]),
        ("moved", vec![]),
    ] {
        assert_eq!(trees.get(FILE, &list(name)), Some(&stages[..]), "{name}");
    }
    let of = |name: &str| trees.files[&FILE].trees[&list(name)].last;
    assert_eq!((of("b"), of("c"), of("moved")), (1, 2, 9));
    // Nobody has asked for this one, so the session can know a tree.
    assert_eq!(trees.get(FILE, &list("other")), None);
    trees.is_all_known(FILE);
    assert_eq!(trees.get(FILE, &list("other")), Some(&[][..]));

    // That of another file does not move.
    trees.put(FileId(2), &list("a"), vec![stage(1, "a")]);
    trees.follow(FILE, |_| None);
    assert_eq!(trees.get(FileId(2), &list("a")).map(<[_]>::len), Some(1));
    trees.follow(FileId(3), |_| None);
    assert_eq!(trees.get(FileId(3), &list("a")), None);
}

#[test]
fn a_file_of_the_other_kind_has_no_tree() {
    let mut trees = Trees::default();
    trees.put(FILE, &list("a"), vec![stage(1, "a")]);
    trees.put(FileId(2), &list("a"), vec![stage(1, "a")]);
    trees.clear(FILE);
    for path in [ContainerPath(Vec::new()), list("a"), list("b")] {
        assert_eq!(trees.get(FILE, &path), Some(&[][..]), "{path:?}");
    }
    assert_eq!(trees.get(FileId(2), &list("a")).map(<[_]>::len), Some(1));
    // A file that is closed leaves nothing, and one with its path is another one.
    trees.forget(FILE);
    assert_eq!(trees.get(FILE, &list("a")), None);
}
