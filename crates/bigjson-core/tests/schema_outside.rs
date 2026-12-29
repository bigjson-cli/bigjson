//! Reading a schema opens no connection and no file, whatever the schema says (Schema
//! reference, sections 1 and 3.2).

use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::process::Command;

use bigjson_core::schema::{Schema, SchemaError};
use serde_json::{Value, json};

/// How many connections wait at the socket.
fn connections(socket: &TcpListener) -> usize {
    let mut count = 0;
    loop {
        match socket.accept() {
            Ok(_) => count += 1,
            Err(error) if error.kind() == ErrorKind::WouldBlock => return count,
            Err(error) => panic!("{error}"),
        }
    }
}

#[test]
fn a_schema_opens_nothing() {
    let socket = TcpListener::bind("127.0.0.1:0").expect("a socket");
    socket.set_nonblocking(true).expect("it does not wait");
    let host = socket.local_addr().expect("an address").to_string();

    // A schema that is there and that everything could be read from.
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("other.json");
    std::fs::write(&file, "{}").expect("a file");
    let file = file.display().to_string().replace('\\', "/");

    let below = |id: &str, reference: &str| {
        let schema = json!({ "$id": id, "items": { "$ref": reference } });
        (schema, reference.to_owned())
    };
    let alone = |word: &str, reference: &str| (json!({ word: reference }), reference.to_owned());
    let outside: Vec<(Value, String)> = vec![
        alone("$ref", &format!("http://{host}/a.json")),
        alone("$ref", &format!("https://{host}/a.json#/$defs/a")),
        alone("$ref", &format!("//{host}/a.json")),
        alone("$ref", &format!("file://{file}")),
        alone("$ref", &file),
        // This one is beside the test when it runs.
        alone("$ref", "tests/schema/cases.json"),
        alone("$ref", "Cargo.toml#a"),
        alone("$dynamicRef", &format!("http://{host}/a.json#a")),
        below(&format!("http://{host}/root.json"), "a.json"),
        below(&format!("http://{host}/root.json"), "/b/a.json#c"),
        below(&format!("file://{file}"), "./other2.json"),
        below("http:", &format!("//{host}/a.json")),
    ];
    for (schema, reference) in outside {
        let error = Schema::read(&schema.to_string()).err();
        assert_eq!(error, Some(SchemaError::Outside { reference }), "{schema}");
    }
    // What is no reference is read past, and names are only names.
    for schema in [
        json!({ "$schema": format!("http://{host}/schema") }),
        json!({ "$id": format!("http://{host}/schema"), "$ref": "#/$defs/a", "$defs": {"a": {}} }),
        json!({ "$vocabulary": { format!("http://{host}/a"): true } }),
        json!({ "const": { "$ref": format!("http://{host}/a") } }),
        json!({ "x": { "$ref": format!("file://{file}") } }),
    ] {
        let text = schema.to_string();
        assert_eq!(Schema::read(&text).err(), None, "{schema}");
        assert!(Schema::outline(&text).is_ok());
    }
    assert_eq!(connections(&socket), 0);

    // It would have been seen.
    let _own = TcpStream::connect(&host).expect("the socket listens");
    let seen = (0..1_000).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(5));
        connections(&socket) == 1
    });
    assert!(seen, "the socket notices nothing");

    the_program_has_no_client();
}

/// No crate that could fetch something is in the program.
fn the_program_has_no_client() {
    let mut command = Command::new(env!("CARGO"));
    command.args(["tree", "--locked", "--offline", "-p", "bigjson"]);
    command.args(["-e", "normal", "--prefix", "none", "--format", "{p} | {f}"]);
    let output = command.output().expect("cargo is there");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "cargo tree: {errors}");
    let tree = String::from_utf8_lossy(&output.stdout);
    let name = |line: &str| line.split(' ').next().unwrap_or_default().to_owned();
    let names: Vec<String> = tree.lines().map(name).collect();
    for own in ["bigjson", "bigjson-core", "hyper-util"] {
        assert!(names.iter().any(|name| name == own), "{own} is not there");
    }
    const CLIENTS: [&str; 10] = [
        "attohttpc",
        "awc",
        "curl",
        "hyper-rustls",
        "hyper-tls",
        "isahc",
        "jsonschema",
        "minreq",
        "reqwest",
        "ureq",
    ];
    let clients: Vec<_> = names
        .iter()
        .filter(|name| CLIENTS.contains(&name.as_str()))
        .collect();
    assert!(clients.is_empty(), "{clients:?}");
    // The server uses this one, without the half that asks others.
    let features = tree.lines().filter(|line| name(line) == "hyper-util");
    for line in features {
        let features = line.split_once(" | ").map_or("", |(_, features)| features);
        let has_client = features.split(',').any(|one| one.starts_with("client"));
        assert!(!has_client, "{line}");
    }
}
