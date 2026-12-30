//! `schema`: a schema is read and a record checked by it. The input is the schema, byte 0, the
//! record.

use std::io::ErrorKind;
use std::net::TcpListener;
use std::sync::LazyLock;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{self, Condition, Content, Subject};
use bigjson_core::limits::VIOLATIONS_PER_RECORD_MAX;
use bigjson_core::schema::{Checked, Schema};

/// A sentence of the oracle. That nothing panics has none: the fuzzer sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schemas {
    /// A schema that can be read can be read again, and one that cannot has the same error.
    Again,
    /// The same record gets the same answer twice, also when the reasons are asked for.
    Twice,
    /// The kind of a violation is told, also without the reasons.
    Kind,
    /// A reference to the outside is refused, and nothing is opened.
    Outside,
    /// The five shared formats agree with the conditions.
    Formats,
}

/// The formats that conditions have, too.
const SHARED: [&str; 5] = ["email", "uuid", "date-time", "date", "ipv4"];

struct Format {
    name: &'static str,
    schema: Schema,
    condition: Condition,
}

static FORMATS: LazyLock<Vec<Format>> = LazyLock::new(|| {
    let one = |name: &&'static str| Format {
        name,
        schema: Schema::read(&format!("{{\"format\":\"{name}\"}}")).expect("it is a schema"),
        condition: cond::compile(&format!("v is {name}")).expect("it is a condition"),
    };
    SHARED.iter().map(one).collect()
});

/// Hears whoever follows a reference.
static SOCKET: LazyLock<(TcpListener, u16)> = LazyLock::new(|| {
    let socket = TcpListener::bind("127.0.0.1:0").expect("a socket");
    socket.set_nonblocking(true).expect("it does not wait");
    let port = socket.local_addr().expect("an address").port();
    (socket, port)
});

pub fn schema(data: &[u8]) {
    schema_with(data, None);
}

pub fn schema_with(data: &[u8], fault: Option<Schemas>) {
    let Some(at) = data.iter().position(|&byte| byte == 0) else {
        return;
    };
    let record = &data[at + 1..];
    formats(record, fault);
    let Ok(text) = std::str::from_utf8(&data[..at]) else {
        return;
    };
    outside(text, fault);

    let (read, mut again) = (Schema::read(text), Schema::read(text));
    if fault == Some(Schemas::Again) {
        again = Schema::read("[");
    }
    let (read, again) = match (read, again) {
        (Ok(read), Ok(again)) => (read, again),
        (Err(read), Err(again)) if read == again => return,
        (read, again) => panic!(
            "a schema is read twice in the same way: {:?} and {:?}",
            read.err(),
            again.err()
        ),
    };
    let never = Cancel::new();
    let checked = read.check(record, &never).expect("nothing stops it");
    let mut second = again.check(record, &never).expect("nothing stops it");
    if fault == Some(Schemas::Twice) {
        second = Checked::Untested;
    }
    assert_eq!(checked, second, "the same answer twice");
    if let Checked::Breaks(short) = &checked {
        let has_kind = !short.kinds.is_empty() || short.has_others;
        assert!(
            has_kind && fault != Some(Schemas::Kind),
            "a violation has a kind"
        );
    }
    let most = VIOLATIONS_PER_RECORD_MAX;
    let explained = read
        .explain(record, most, &mut { u64::MAX }, &never)
        .expect("nothing stops it");
    match (&checked, &explained) {
        (Checked::Breaks(short), Checked::Breaks(long)) => assert!(
            short.kinds == long.kinds
                && short.has_others == long.has_others
                && short.first.is_empty()
                && (1..=most).contains(&long.first.len()),
            "the same answer twice: {short:?} and {long:?}"
        ),
        _ => assert_eq!(checked, explained, "the same answer twice"),
    }
}

/// The schema with a reference to the outside beside it is refused.
fn outside(text: &str, fault: Option<Schemas>) {
    let (socket, port) = &*SOCKET;
    let reference = format!("http://127.0.0.1:{port}/a.json");
    // The schema can give itself that address, and then it is inside.
    if text.contains(&port.to_string()) || text.contains('\\') {
        return;
    }
    let both = format!("{{\"allOf\":[{text}\n,{{\"$ref\":\"{reference}\"}}]}}");
    let read = Schema::read(&both);
    assert!(
        read.is_err() && fault != Some(Schemas::Outside),
        "a reference to the outside is refused: {both}"
    );
    let heard = socket.accept().map(|_| ()).map_err(|error| error.kind());
    assert_eq!(
        heard,
        Err(ErrorKind::WouldBlock),
        "a reference to the outside is refused: somebody asks for it"
    );
}

/// A text as the only value, and as a member for the condition.
fn formats(record: &[u8], fault: Option<Schemas>) {
    if !record.trim_ascii_start().starts_with(b"\"") {
        return;
    }
    let member = [b"{\"v\":", record, b"}"].concat();
    let subject = Subject {
        content: Content::Text(&member),
        number: Some(1),
        key: None,
    };
    for format in &*FORMATS {
        let checked = format.schema.check(record, &Cancel::new());
        let fits = match checked.expect("nothing stops it") {
            Checked::Fits => true,
            Checked::Breaks(_) => false,
            Checked::Broken => return,
            Checked::Untested => panic!("a format is tested"),
        };
        let is_true = format.condition.test(&subject).is_true();
        let is_true = is_true != (fault == Some(Schemas::Formats));
        assert_eq!(
            fits,
            is_true,
            "a schema and a condition agree about {}: {:?}",
            format.name,
            String::from_utf8_lossy(record)
        );
    }
}
