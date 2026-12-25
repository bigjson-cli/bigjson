//! `stages.*` over the socket (design spec, section 8b).

mod support;

use serde_json::json;
use support::server::Server;

/// Until the trees are there. Nothing may look as if it had worked.
#[test]
fn stages_are_refused_for_now() {
    let server = Server::new();
    let path = server.write("a.jsonl", "1\n");
    let mut tab = server.tab();
    let file = tab.open(&path)["id"].clone();
    let add = json!({ "kind": "add", "text": "a" });
    for (op, fields) in [
        ("stages.get", json!({ "file": file, "container": [] })),
        (
            "stages.change",
            json!({ "file": file, "container": [], "change": add }),
        ),
        ("stages.text", json!({ "within": [{ "text": "a" }] })),
    ] {
        let id = tab.send(op, fields);
        let error = tab.answer(id);
        let said = (&error["code"], &error["message"]);
        let expected = "This version of bigjson cannot do this yet.";
        assert_eq!(said, (&json!("internal"), &json!(expected)), "{op}");
    }
}
