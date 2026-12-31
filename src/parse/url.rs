//! Addresses, as the URL standard reads and writes them: https://url.spec.whatwg.org/.

use std::fmt::{self, Display, Write};
use std::net::Ipv6Addr;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Url {
    pub scheme: String,
    pub username: String,
    pub password: String,
    /// As an address writes it, so an IPv6 host stands in brackets. None is not the same as empty.
    pub host: Option<String>,
    /// None if it is the usual one of the scheme.
    pub port: Option<u16>,
    /// What stands between the slashes. An opaque path is one piece without a slash before it.
    pub path: Vec<String>,
    /// Such as the path of `mailto:a@b.c`.
    pub opaque: bool,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        "ftp" => Some(21),
        _ => None,
    }
}

fn is_special(scheme: &str) -> bool {
    scheme == "file" || default_port(scheme).is_some()
}

/// None stands for the word "failure" of the standard. All its states are here, in the same order, as plain functions.
pub fn parse(input: &str, base: Option<&Url>) -> Option<Url> {
    let input = input.trim_matches(|c| c <= ' ').replace(['\t', '\n', '\r'], "");
    // No state looks past these two marks, so they can be found first.
    let (rest, fragment) = split(&input, '#');
    let (rest, query) = split(rest, '?');
    let mut url = Url::default();
    match scheme(rest) {
        Some(scheme) => {
            url.scheme = scheme.to_ascii_lowercase();
            let rest = &rest[scheme.len() + 1..];
            let base = base.filter(|base| base.scheme == url.scheme && !base.opaque);
            if url.scheme == "file" {
                url.file(rest, query, base)?;
            } else if is_special(&url.scheme) {
                match base {
                    Some(base) if !rest.starts_with("//") => url.relative(rest, query, base)?,
                    _ => url.authority(rest.trim_start_matches(['/', '\\']))?,
                }
            } else if let Some(rest) = rest.strip_prefix("//") {
                url.authority(rest)?;
            } else if let Some(rest) = rest.strip_prefix('/') {
                url.add_path(rest);
            } else {
                url.opaque = true;
                let mut path = encode(rest, |_| false);
                if path.ends_with(' ') && (query.is_some() || fragment.is_some()) {
                    path.truncate(path.len() - 1);
                    path.push_str("%20");
                }
                url.path.push(path);
            }
        }
        None => {
            let base = base?;
            if base.opaque {
                if !input.starts_with('#') {
                    return None;
                }
                url = base.clone();
            } else {
                url.scheme = base.scheme.clone();
                if url.scheme == "file" { url.file(rest, query, Some(base))? } else { url.relative(rest, query, base)? }
            }
        }
    }
    if let Some(query) = query {
        let special = is_special(&url.scheme);
        url.query = Some(encode(query, |c| matches!(c, ' ' | '"' | '#' | '<' | '>') || (special && c == '\'')));
    }
    url.fragment = fragment.map(|fragment| encode(fragment, |c| matches!(c, ' ' | '"' | '<' | '>' | '`')));
    Some(url)
}

fn split(text: &str, mark: char) -> (&str, Option<&str>) {
    text.split_once(mark).map_or((text, None), |(before, after)| (before, Some(after)))
}

fn scheme(text: &str) -> Option<&str> {
    let (scheme, _) = text.split_once(':')?;
    let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    (scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(fits)).then_some(scheme)
}

impl Url {
    fn is_slash(&self, c: char) -> bool {
        c == '/' || (c == '\\' && is_special(&self.scheme))
    }

    fn strip_slash<'a>(&self, text: &'a str) -> Option<&'a str> {
        text.strip_prefix(|c| self.is_slash(c))
    }

    /// An address without a scheme of its own, seen from a base that is not a file.
    fn relative(&mut self, rest: &str, query: Option<&str>, base: &Url) -> Option<()> {
        let after_slash = self.strip_slash(rest);
        if let Some(rest) = after_slash.and_then(|rest| self.strip_slash(rest)) {
            let special = is_special(&self.scheme);
            return self.authority(if special { rest.trim_start_matches(['/', '\\']) } else { rest });
        }
        *self = Url { path: Vec::new(), query: None, fragment: None, ..base.clone() };
        match after_slash {
            Some(rest) => self.add_path(rest),
            None => self.add_relative_path(rest, query, base),
        }
        Some(())
    }

    fn add_relative_path(&mut self, rest: &str, query: Option<&str>, base: &Url) {
        self.path = base.path.clone();
        if !rest.is_empty() {
            self.shorten();
            self.add_path(rest);
        } else if query.is_none() {
            self.query = base.query.clone();
        }
    }

    /// Name, password, host, port and path.
    fn authority(&mut self, rest: &str) -> Option<()> {
        let end = rest.find(|c| self.is_slash(c)).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(end);
        let host = match authority.rsplit_once('@') {
            Some((_, "")) => return None,
            Some((user, host)) => {
                let (name, password) = split(user, ':');
                (self.username, self.password) = (encode(name, in_user), encode(password.unwrap_or(""), in_user));
                host
            }
            None => authority,
        };
        // The colons of an IPv6 address stand in brackets.
        let colon = host.rfind(':').filter(|&at| !host[at..].contains(']'));
        let colon = colon.map(|last| if host.starts_with('[') { last } else { host.find(':').unwrap_or(last) });
        let (host, port) = colon.map_or((host, ""), |at| (&host[..at], &host[at + 1..]));
        if host.is_empty() && (colon.is_some() || is_special(&self.scheme)) {
            return None;
        }
        self.host = Some(parse_host(host, is_special(&self.scheme))?);
        if !port.is_empty() {
            if !port.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            self.port = Some(port.parse().ok()?).filter(|&port| Some(port) != default_port(&self.scheme));
        }
        self.start_path(path);
        Some(())
    }

    fn file(&mut self, rest: &str, query: Option<&str>, base: Option<&Url>) -> Option<()> {
        self.host = Some(String::new());
        let Some(after_slash) = self.strip_slash(rest) else {
            match base {
                Some(base) => {
                    self.host = base.host.clone();
                    if starts_with_drive(rest) {
                        self.add_path(rest);
                    } else {
                        self.add_relative_path(rest, query, base);
                    }
                }
                None => self.add_path(rest),
            }
            return Some(());
        };
        let Some(rest) = self.strip_slash(after_slash) else {
            if let Some(base) = base {
                self.host = base.host.clone();
                let drive = base.path.first().filter(|first| is_drive(first) && first.ends_with(':'));
                if let Some(drive) = drive.filter(|_| !starts_with_drive(after_slash)) {
                    self.path.push(drive.clone());
                }
            }
            self.add_path(after_slash);
            return Some(());
        };
        let end = rest.find(['/', '\\']).unwrap_or(rest.len());
        if is_drive(&rest[..end]) {
            self.add_path(rest);
            return Some(());
        }
        if end > 0 {
            self.host =
                Some(parse_host(&rest[..end], true)?).map(|host| if host == "localhost" { "".into() } else { host });
        }
        self.start_path(&rest[end..]);
        Some(())
    }

    fn start_path(&mut self, rest: &str) {
        if !rest.is_empty() || is_special(&self.scheme) {
            self.add_path(self.strip_slash(rest).unwrap_or(rest));
        }
    }

    /// What comes after the first slash.
    fn add_path(&mut self, rest: &str) {
        let special = is_special(&self.scheme);
        let mut pieces = rest.split(|c| c == '/' || (special && c == '\\')).peekable();
        while let Some(piece) = pieces.next() {
            let is_last = pieces.peek().is_none();
            let dots = piece.replace("%2e", ".").replace("%2E", ".");
            if dots == ".." {
                self.shorten();
            }
            if dots == "." || dots == ".." {
                if is_last {
                    self.path.push(String::new());
                }
            } else if self.scheme == "file" && self.path.is_empty() && is_drive(piece) {
                self.path.push(format!("{}:", &piece[..1]));
            } else {
                self.path.push(encode(piece, in_path));
            }
        }
    }

    fn shorten(&mut self) {
        let is_only_drive = self.scheme == "file" && self.path.len() == 1 && is_drive(&self.path[0]);
        if !(is_only_drive && self.path[0].ends_with(':')) {
            self.path.pop();
        }
    }

    pub fn pathname(&self) -> String {
        if self.opaque { self.path.concat() } else { self.path.iter().map(|piece| format!("/{piece}")).collect() }
    }

    /// Host and port.
    pub fn host_and_port(&self) -> String {
        let host = self.host.as_deref().unwrap_or("");
        self.port.map_or(host.to_string(), |port| format!("{host}:{port}"))
    }

    /// Scheme, host and port, or "null" where there is nothing to compare.
    pub fn origin(&self) -> String {
        if default_port(&self.scheme).is_some() {
            return format!("{}://{}", self.scheme, self.host_and_port());
        }
        let inner =
            parse(&self.pathname(), None).filter(|inner| self.scheme == "blob" && inner.scheme.starts_with("http"));
        inner.map_or("null".to_string(), |inner| inner.origin())
    }

}

impl Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:", self.scheme)?;
        if self.host.is_some() {
            f.write_str("//")?;
            if !self.username.is_empty() || !self.password.is_empty() {
                f.write_str(&self.username)?;
                if !self.password.is_empty() {
                    write!(f, ":{}", self.password)?;
                }
                f.write_char('@')?;
            }
            f.write_str(&self.host_and_port())?;
        } else if !self.opaque && self.path.len() > 1 && self.path[0].is_empty() {
            // Without this the path would read as a host.
            f.write_str("/.")?;
        }
        f.write_str(&self.pathname())?;
        if let Some(query) = &self.query {
            write!(f, "?{query}")?;
        }
        if let Some(fragment) = &self.fragment {
            write!(f, "#{fragment}")?;
        }
        Ok(())
    }
}

/// A drive of Windows: `C:` or `C|`.
fn is_drive(text: &str) -> bool {
    matches!(text.as_bytes(), [letter, b':' | b'|'] if letter.is_ascii_alphabetic())
}

fn starts_with_drive(text: &str) -> bool {
    text.get(..2).is_some_and(is_drive) && matches!(text.as_bytes().get(2), None | Some(b'/' | b'\\'))
}

fn in_path(c: char) -> bool {
    matches!(c, ' ' | '"' | '#' | '<' | '>' | '?' | '^' | '`' | '{' | '}')
}

fn in_user(c: char) -> bool {
    in_path(c) || matches!(c, '/' | ':' | ';' | '=' | '@' | '[' | '\\' | ']' | '|')
}

/// Percent encoding of what is not printable ASCII, and of the characters that this part of an address does not hold.
fn encode(text: &str, more: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if (' '..='~').contains(&c) && !more(c) {
            out.push(c);
        } else {
            encode_bytes(c.encode_utf8(&mut [0; 4]).as_bytes(), &mut out);
        }
    }
    out
}

fn encode_bytes(bytes: &[u8], out: &mut String) {
    for byte in bytes {
        let _ = write!(out, "%{byte:02X}");
    }
}

/// The address of a file, from its whole path.
pub fn from_path(path: &[u8]) -> Url {
    let mut address = "file://".to_string();
    for &byte in path {
        if byte.is_ascii_alphanumeric() || b"/-_.~!$&'()*+,;=:@".contains(&byte) {
            address.push(byte as char);
        } else {
            encode_bytes(&[byte], &mut address);
        }
    }
    parse(&address, None).unwrap_or_default()
}

pub fn decode(text: &str) -> Vec<u8> {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    let hex = |at: usize| bytes.get(at).and_then(|&b| (b as char).to_digit(16));
    while i < bytes.len() {
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (byte, ..) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    out
}

fn is_forbidden_in_host(c: char) -> bool {
    matches!(
        c,
        '\0' | '\t' | '\n' | '\r' | ' ' | '#' | '/' | ':' | '<' | '>' | '?' | '@' | '[' | '\\' | ']' | '^' | '|'
    )
}

fn parse_host(text: &str, special: bool) -> Option<String> {
    if let Some(rest) = text.strip_prefix('[') {
        return rest.strip_suffix(']')?.parse().ok().map(write_ipv6);
    }
    if !special {
        return (!text.contains(is_forbidden_in_host)).then(|| encode(text, |_| false));
    }
    let host = text.to_ascii_lowercase();
    if host.is_empty() || host.contains(|c: char| is_forbidden_in_host(c) || c.is_ascii_control() || c == '%') {
        return None;
    }
    Some(host)
}

/// The longest run of zeros, if it has two or more, becomes "::".
fn write_ipv6(address: Ipv6Addr) -> String {
    let parts = address.segments();
    let run = |start: usize| parts[start..].iter().take_while(|&&part| part == 0).count();
    let longest = (0..8).rev().max_by_key(|&start| run(start)).filter(|&start| run(start) > 1);
    let hex = |parts: &[u16]| parts.iter().map(|part| format!("{part:x}")).collect::<Vec<_>>().join(":");
    match longest {
        Some(start) => format!("[{}::{}]", hex(&parts[..start]), hex(&parts[start + run(start)..])),
        None => format!("[{}]", hex(&parts)),
    }
}
