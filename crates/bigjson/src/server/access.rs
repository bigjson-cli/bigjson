//! Who may ask: the token of this run, the names that count as this computer,
//! and the page that a request comes from (design spec, section 12, "Access").

use std::fmt;
use std::net::IpAddr;

use axum::http::HeaderMap;
use axum::http::header::{COOKIE, HOST, ORIGIN};
use bigjson_core::limits::TOKEN_BYTES;
use subtle::ConstantTimeEq;

/// The port of `http://` when a `Host` names none.
const DEFAULT_PORT: u16 = 80;

/// The secret of this run, as hex digits.
pub(super) struct Token(String);

impl Token {
    pub fn new() -> Result<Self, getrandom::Error> {
        let mut bytes = [0; TOKEN_BYTES];
        getrandom::fill(&mut bytes)?;
        Ok(Self(
            bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        ))
    }

    /// Takes as long for a text that is almost right as for one that is not.
    pub fn is(&self, given: &str) -> bool {
        self.0.as_bytes().ct_eq(given.as_bytes()).into()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// So that no message can show it by accident.
impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token")
    }
}

/// A `Host` that was checked. It holds nothing but a name or an address of this
/// computer and a port, so it may be written into a header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Host {
    /// As it was sent.
    pub text: String,
    pub port: u16,
}

impl Host {
    /// Cookies are shared by all ports of a name. Without the port in it, a
    /// forwarded server and a local one would overwrite each other's cookie.
    pub fn cookie_name(&self) -> String {
        format!("bigjson_{}", self.port)
    }
}

/// The names that a request may call this computer.
#[derive(Debug)]
pub(super) struct Hosts {
    /// Beside `127.0.0.1`, `[::1]` and `localhost`.
    pub addresses: Vec<IpAddr>,
}

impl Hosts {
    /// The `Host` of a request, if it names this computer. Everything else is
    /// refused: a foreign page can make its own name point here.
    pub fn check(&self, headers: &HeaderMap) -> Option<Host> {
        let mut values = headers.get_all(HOST).iter();
        let host = values.next()?.to_str().ok()?;
        if values.next().is_some() {
            return None;
        }
        self.read(host)
    }

    fn read(&self, host: &str) -> Option<Host> {
        let name_end = if host.starts_with('[') {
            host.find(']')? + 1
        } else {
            host.find(':').unwrap_or(host.len())
        };
        let (name, port) = host.split_at(name_end);
        let port = match port.strip_prefix(':') {
            // `parse` alone would accept a sign.
            Some(port) if port.bytes().all(|byte| byte.is_ascii_digit()) => port.parse().ok()?,
            None if port.is_empty() => DEFAULT_PORT,
            _ => return None,
        };
        self.is_here(name).then(|| Host {
            text: host.to_owned(),
            port,
        })
    }

    fn is_here(&self, name: &str) -> bool {
        if name.eq_ignore_ascii_case("localhost") {
            return true;
        }
        let address = match name.strip_prefix('[') {
            Some(rest) => rest
                .strip_suffix(']')
                .and_then(|address| address.parse().ok())
                .map(IpAddr::V6),
            None => name.parse().ok().map(IpAddr::V4),
        };
        address.is_some_and(|address| {
            address == IpAddr::from([127, 0, 0, 1])
                || address == IpAddr::from([0, 0, 0, 0, 0, 0, 0, 1])
                || self.addresses.contains(&address)
        })
    }
}

/// Whether one of the cookies is the one that the link sets.
pub(super) fn has_cookie(headers: &HeaderMap, host: &Host, token: &Token) -> bool {
    let name = host.cookie_name();
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .any(|(cookie, value)| cookie == name && token.is(value))
}

/// Whether the request comes from the page of this server.
pub(super) fn is_own_origin(headers: &HeaderMap, host: &Host) -> bool {
    let mut origins = headers.get_all(ORIGIN).iter();
    let origin = origins.next().and_then(|origin| origin.to_str().ok());
    origins.next().is_none()
        && origin.and_then(|origin| origin.strip_prefix("http://")) == Some(&host.text)
}

/// The token in the query of the link. `None` when there is no `t`.
pub(super) fn token_of_link(query: Option<&str>) -> Option<&str> {
    query?.split('&').find_map(|part| part.strip_prefix("t="))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_of_this_computer_are_hosts() {
        let hosts = Hosts {
            addresses: vec![
                IpAddr::from([192, 0, 2, 7]),
                "2001:db8::7".parse().expect("an address"),
            ],
        };
        for (text, port) in [
            ("localhost", 80),
            ("LOCALHOST:1", 1),
            ("127.0.0.1:4190", 4190),
            ("[::1]", 80),
            ("[::1]:9999", 9999),
            ("192.0.2.7:4190", 4190),
            ("[2001:db8::7]:4190", 4190),
        ] {
            let host = hosts.read(text).map(|host| host.port);
            assert_eq!(host, Some(port), "{text}");
        }
        for text in [
            "",
            "example.com",
            "127.0.0.1.example.com",
            "localhost.",
            "127.1",
            "0.0.0.0",
            "192.0.2.8",
            "[::1",
            "::1",
            "[::1]x",
            "[127.0.0.1]",
            "localhost:",
            "localhost:x",
            "localhost:+80",
            "localhost:70000",
            "a@localhost",
            "localhost; script-src *",
        ] {
            assert_eq!(hosts.read(text), None, "{text}");
        }
    }

    #[test]
    fn a_token_is_never_printed() {
        let token = Token::new().expect("random bytes");
        assert_eq!(token.as_str().len(), 2 * TOKEN_BYTES);
        assert_eq!(format!("{token:?}"), "Token");
        assert!(token.is(token.as_str()) && !token.is("") && !token.is(&token.as_str()[1..]));
    }
}
