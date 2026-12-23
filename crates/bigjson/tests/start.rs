//! How the server and the program start and end (design spec, sections 12 and
//! 13).

mod support;

use std::net::TcpListener;

use bigjson::server::testing::Hooks;
use bigjson_core::limits::{FIRST_PORT, LAST_PORT};
use support::server::Place;

#[test]
fn the_first_free_port_is_taken() {
    // Without `--port`, so it does not go through the helper that adds one.
    let first = TcpListener::bind(("127.0.0.1", FIRST_PORT));
    let server = Place::new()
        .try_start_as_given(&[], Hooks::default())
        .expect("a port is free");
    let port = server.address().port();
    if first.is_ok() {
        assert!((FIRST_PORT + 1..=LAST_PORT).contains(&port), "{port}");
        // Tests that run beside this one take none of these ports, but another
        // program can.
        if TcpListener::bind(("127.0.0.1", FIRST_PORT + 1)).is_ok() {
            panic!("the next port was free, but {port} was taken");
        }
    } else {
        eprintln!("port {FIRST_PORT} is in use: only the range is checked");
        assert!((FIRST_PORT..=LAST_PORT).contains(&port), "{port}");
    }
}
