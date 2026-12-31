//! Messages of the language server protocol: JSON with a header that gives the
//! length.

use std::io::{self, BufRead, Read, Write};

use serde_json::{Value, json};

/// The longest message that is accepted, in bytes.
const LIMIT: usize = 256 << 20;

/// Reads one message, or `None` at the end of the input.
///
/// # Errors
///
/// Fails if the input does not follow the protocol, after which nothing that
/// comes later can be understood.
pub fn read(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let invalid = |text: &str| io::Error::new(io::ErrorKind::InvalidData, text.to_owned());
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.by_ref().take(4096).read_line(&mut line)? == 0 {
            return if length.is_none() { Ok(None) } else { Err(invalid("incomplete header")) };
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(invalid("a header has no colon"));
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().ok().filter(|length| *length <= LIMIT);
            if length.is_none() {
                return Err(invalid("impossible length of a message"));
            }
        }
    }
    let length = length.ok_or_else(|| invalid("the length of a message is missing"))?;
    let mut body = Vec::new();
    // Memory is taken as the message arrives, not on the word of its header.
    if input.by_ref().take(length as u64).read_to_end(&mut body)? < length {
        return Err(invalid("incomplete message"));
    }
    serde_json::from_slice(&body).map(Some).map_err(|error| invalid(&error.to_string()))
}

/// Writes one message.
///
/// # Errors
///
/// Fails if the output does.
pub fn write(output: &mut dyn Write, message: &Value) -> io::Result<()> {
    let body = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()
}

/// Why a request was not answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The number that the protocol gives to the kind of problem.
    pub code: i32,
    /// What the user should know.
    pub message: String,
}

impl Refusal {
    /// The method is not known.
    pub const UNKNOWN_METHOD: i32 = -32601;
    /// The arguments make no sense.
    pub const INVALID: i32 = -32602;
    /// The server has a mistake.
    pub const INTERNAL: i32 = -32603;
    /// Nothing was asked for that is possible now.
    pub const FAILED: i32 = -32803;
    /// Somebody gave the request up.
    pub const CANCELLED: i32 = -32800;
    /// A file changed, so that an answer would be about another one.
    pub const CHANGED: i32 = -32801;
    /// The first request must be `initialize`.
    pub const NOT_READY: i32 = -32002;
    /// The server is about to end.
    pub const ENDING: i32 = -32600;

    /// A request that is understood but cannot be met.
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

/// The answer to a request.
#[must_use]
pub fn answer(id: &Value, result: Result<Value, Refusal>) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Refusal { code, message }) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(input: &str) -> Vec<Result<Option<Value>, String>> {
        let mut input = input.as_bytes();
        let mut found = Vec::new();
        loop {
            let next = read(&mut input).map_err(|error| error.to_string());
            let last = !matches!(next, Ok(Some(_)));
            found.push(next);
            if last {
                return found;
            }
        }
    }

    #[test]
    fn reads_what_it_writes() {
        let mut text = Vec::new();
        write(&mut text, &json!({ "a": "\u{e9}" })).unwrap();
        write(&mut text, &json!(2)).unwrap();
        let found = all(std::str::from_utf8(&text).unwrap());
        assert_eq!(found, [Ok(Some(json!({ "a": "\u{e9}" }))), Ok(Some(json!(2))), Ok(None)]);
    }

    #[test]
    fn accepts_other_headers_in_any_case() {
        let text = "Content-Type: x\r\ncontent-length: 1\r\n\r\n7";
        assert_eq!(all(text), [Ok(Some(json!(7))), Ok(None)]);
    }

    #[test]
    fn refuses_damaged_input() {
        for text in [
            "Content-Length: 9\r\n\r\n12",
            "Content-Length: 99999999999\r\n\r\n",
            "Content-Length: -1\r\n\r\n",
            "Content-Type: x\r\n\r\n",
            "nonsense\r\n\r\n",
            "Content-Length: 1\r\n\r\n{",
            "Content-Length: 1\r\n",
        ] {
            assert!(all(text)[0].is_err(), "{text}");
        }
    }
}
