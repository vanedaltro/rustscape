//! Names of files in the protocol, which are URIs.

use std::fmt::Write;

/// The scheme of texts that stand in no file, such as the built-in library.
pub const VIRTUAL: &str = "rustscape:/";

/// The path that a URI stands for, or `None` if it is not a file here. A text
/// of the library has the path that it has within the library.
#[must_use]
pub fn to_path(uri: &str) -> Option<String> {
    if let Some(path) = uri.strip_prefix(VIRTUAL) {
        return decoded(path.trim_start_matches('/'));
    }
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let path = decoded(rest.split(['?', '#']).next().unwrap_or(rest))?;
    if !cfg!(windows) {
        return path.starts_with('/').then_some(path);
    }
    let drive = path.strip_prefix('/').filter(|rest| rest.as_bytes().get(1) == Some(&b':'));
    Some(match drive {
        // Editors differ in how they write the letter of the drive.
        Some(path) => {
            let (letter, rest) = path.split_at(1);
            letter.to_ascii_uppercase() + &rest.replace('/', "\\")
        }
        None => format!("\\\\{}", path.replace('/', "\\")),
    })
}

fn decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
        let value = digit(rest.next())? * 16 + digit(rest.next())?;
        bytes.push(u8::try_from(value).ok()?);
    }
    String::from_utf8(bytes).ok().filter(|path| !path.contains('\0'))
}

/// The URI of a file with an absolute path, or of a text in the library.
#[must_use]
pub fn from_path(path: &str) -> String {
    let absolute = std::path::Path::new(path).is_absolute();
    let path = if cfg!(windows) { path.replace('\\', "/") } else { path.to_owned() };
    let mut uri = match (absolute, path.strip_prefix("//")) {
        (false, _) => VIRTUAL.to_owned(),
        (true, Some(_)) => "file:".to_owned(),
        (true, None) if path.starts_with('/') => "file://".to_owned(),
        (true, None) => "file:///".to_owned(),
    };
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn converts_paths() {
        for (path, uri) in [
            ("/a/b c.scape", "file:///a/b%20c.scape"),
            ("/a/+x/\u{e9}#.va", "file:///a/%2Bx/%C3%A9%23.va"),
        ] {
            assert_eq!(from_path(path), uri);
            assert_eq!(to_path(uri).as_deref(), Some(path));
        }
        assert_eq!(to_path("file://localhost/a+b").as_deref(), Some("/a+b"));
    }

    #[cfg(windows)]
    #[test]
    fn converts_paths() {
        assert_eq!(from_path("C:\\a\\b c.scape"), "file:///C%3A/a/b%20c.scape");
        assert_eq!(to_path("file:///c%3A/a/b%20c.scape").as_deref(), Some("C:\\a\\b c.scape"));
        assert_eq!(to_path("file:///C:/a").as_deref(), Some("C:\\a"));
    }

    #[test]
    fn names_texts_of_the_library() {
        let path = "foundation/electrical/branch.scape";
        assert_eq!(from_path(path), "rustscape:/foundation/electrical/branch.scape");
        assert_eq!(to_path(&from_path(path)).as_deref(), Some(path));
    }

    #[test]
    fn refuses_what_is_no_file() {
        for uri in ["untitled:Untitled-1", "http://a/b", "file:///%zz", "file:///%2", "file:///%00"]
        {
            assert_eq!(to_path(uri), None, "{uri}");
        }
    }
}
