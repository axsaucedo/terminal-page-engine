//! `page-engine serve ROOT`: one JSON request per line in, one line out. The test runners ask through it.

use crate::json::Json;
use std::io::{self, BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A hostile page may nest deep. This is only address space until a request uses it.
const STACK: usize = 256 << 20;

pub fn serve() -> io::Result<()> {
    let (mut input, mut out) = (io::stdin().lock(), io::stdout().lock());
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line)? > 0 {
        let answer = answer(&line);
        writeln!(out, "{answer}")?;
        out.flush()?;
        line.clear();
    }
    Ok(())
}

/// One request on a thread of its own, so that a page that breaks costs one answer and not the program.
fn answer(line: &[u8]) -> Json {
    let work = || match catch_unwind(AssertUnwindSafe(|| request(line))) {
        Ok(result) => result,
        Err(_) => Err("the engine panicked on this request".to_string()),
    };
    let result = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, work);
        thread.map_err(|e| format!("no thread for this request: {e}"))?.join().unwrap_or(Err("the thread died".into()))
    });
    result.unwrap_or_else(|error| Json::Object(vec![("error".into(), Json::Text(error))]))
}

fn request(line: &[u8]) -> Result<Json, String> {
    let text = std::str::from_utf8(line).map_err(|_| "the line is not UTF-8")?;
    let request = Json::parse(text)?;
    let kind = request.get("kind").and_then(Json::as_str).ok_or("the request has no kind")?;
    Err(format!("unknown kind: {kind}"))
}
