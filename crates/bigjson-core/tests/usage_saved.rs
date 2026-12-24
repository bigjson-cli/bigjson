//! How a caller uses `saved`: seals for what is kept in a session, and the folder
//! that holds the indexes of a file.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use bigjson_core::saved::{IndexFolder, Seal};

fn hex(bytes: [u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Asserts that no two seals of the same content are equal.
#[track_caller]
fn all_differ<const N: usize>(seals: [Seal; N]) {
    let different: HashSet<_> = seals.iter().map(|seal| seal.of(b"content")).collect();
    assert_eq!(different.len(), N);
}

#[test]
fn a_seal_belongs_to_one_secret() {
    let (one, other) = (Seal::new([1; 32]), Seal::new([2; 32]));
    assert_ne!(one.of(b"content"), other.of(b"content"));
    assert_ne!(one.of(b"content"), one.of(b"another"));
    assert_eq!(one.of(b"content"), Seal::new([1; 32]).of(b"content"));
}

#[test]
fn a_seal_belongs_to_one_purpose() {
    let seal = Seal::new([1; 32]);
    all_differ([
        seal.clone(),
        // The same letters, divided in another place.
        seal.within("a", "bc"),
        seal.within("ab", "c"),
        seal.within("", "abc"),
        seal.within("abc", ""),
        // One kind, two names.
        seal.within("file", "1"),
        seal.within("file", "2"),
        // One inside the other, in both orders.
        seal.within("file", "1").within("session", "2"),
        seal.within("session", "2").within("file", "1"),
    ]);
    assert_eq!(
        seal.within("a", "bc").of(b"content"),
        seal.within("a", "bc").of(b"content")
    );
}

/// Worked out apart from this program. When this changes, every session on a disk
/// is one of somebody else.
#[test]
fn a_seal_is_made_as_it_is_written_down() {
    let seal = Seal::new([7; 32]);
    assert_eq!(
        hex(seal.of(b"content")),
        "bf1aefd4abdaf50574cf8630e8788edd1c275f43f083d86f1e2992891ff49b3c"
    );
    assert_eq!(
        hex(seal.within("session", "é-12345678").of(b"content")),
        "b518c8e3d0ccf10544965ccf77db4e3b8b1da237f6cf6669d0520ed6f30a4c6f"
    );
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    fs::write(path, vec![b'x'; bytes]).expect("the file is written");
}

/// The bytes of the record indexes and of the field indexes in a folder.
fn sizes(folder: &Path) -> (u64, u64) {
    IndexFolder::new(folder.to_owned(), Seal::new([1; 32])).sizes()
}

#[test]
fn sizes_count_both_kinds() {
    let place = tempfile::tempdir().expect("a folder");
    let folder = place.path().join("9c1e5b0a77d2f413");
    write(&folder.join("0123456789abcdef.index"), 1);
    write(&folder.join("fedcba9876543210.index"), 20);
    write(&folder.join("0123456789abcdef").join("records.data"), 300);
    write(&folder.join("0123456789abcdef").join("records.list"), 4_000);
    write(
        &folder.join("fedcba9876543210").join("1a2b3c4d.data"),
        50_000,
    );
    assert_eq!(sizes(&folder), (21, 54_300));

    // Neither of the two.
    write(&folder.join("identity"), 600_000);
    write(&folder.join("notes.txt"), 600_000);
    write(&folder.join("0123456789abcde.index"), 600_000);
    write(&folder.join("0123456789ABCDEF.index"), 600_000);
    write(&folder.join("notes").join("records.data"), 600_000);
    assert_eq!(sizes(&folder), (21, 54_300));

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = place.path().join("outside");
        write(&outside.join("a.data"), 600_000);
        let links = [
            (
                outside.join("a.data"),
                folder.join("1111111111111111.index"),
            ),
            (outside.clone(), folder.join("1111111111111111")),
            (
                outside.join("a.data"),
                folder.join("0123456789abcdef").join("1a2b3c4d.data"),
            ),
        ];
        for (to, link) in links {
            symlink(to, link).expect("a link");
        }
        assert_eq!(sizes(&folder), (21, 54_300));
    }
}

#[test]
fn a_folder_that_is_not_there_takes_nothing() {
    let place = tempfile::tempdir().expect("a folder");
    assert_eq!(sizes(&place.path().join("9c1e5b0a77d2f413")), (0, 0));
    #[cfg(unix)]
    {
        let real = place.path().join("real");
        write(&real.join("0123456789abcdef.index"), 5);
        assert_eq!(sizes(&real), (5, 0));
        let link = place.path().join("link");
        std::os::unix::fs::symlink(&real, &link).expect("a link");
        assert_eq!(sizes(&link), (0, 0));
    }
}

#[test]
fn a_folder_knows_its_path_and_its_seal() {
    let folder = IndexFolder::new("indexes/9c1e5b0a77d2f413".into(), Seal::new([1; 32]));
    assert_eq!(folder.path(), Path::new("indexes/9c1e5b0a77d2f413"));
    assert_eq!(
        folder.seal().of(b"content"),
        Seal::new([1; 32]).of(b"content")
    );
    assert!(!folder.path().exists());
}
