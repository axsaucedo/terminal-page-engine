// Cut down from ph view (view/src/term.rs), which is by the same owner. The table of marks is that of ph itself (src/pictures.rs).
//! The terminal: what it can show, what is typed and pointed at in it, and the pictures in it. All goes through /dev/tty, because a page can come from
//! standard input.

use crate::mac::{self, Keys};
use std::fs::{self, DirBuilder, File};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Stands for a part of a picture.
pub const PLACE: char = '\u{10EEEE}';

/// How many rows one picture has.
pub const ROWS: usize = 8;

/// The characters that say which row and which column of a picture a cell has, in their order, as the kitty graphics protocol lists them: 297 in
/// ranges, both ends included.
#[rustfmt::skip]
const MARKS: [(u32, u32); 86] = [
    (0x305, 0x305), (0x30d, 0x30e), (0x310, 0x310), (0x312, 0x312), (0x33d, 0x33f), (0x346, 0x346), (0x34a, 0x34c), (0x350, 0x352), (0x357, 0x357), (0x35b, 0x35b),
    (0x363, 0x36f), (0x483, 0x487), (0x592, 0x595), (0x597, 0x599), (0x59c, 0x5a1), (0x5a8, 0x5a9), (0x5ab, 0x5ac), (0x5af, 0x5af), (0x5c4, 0x5c4), (0x610, 0x617),
    (0x657, 0x65b), (0x65d, 0x65e), (0x6d6, 0x6dc), (0x6df, 0x6e2), (0x6e4, 0x6e4), (0x6e7, 0x6e8), (0x6eb, 0x6ec), (0x730, 0x730), (0x732, 0x733), (0x735, 0x736),
    (0x73a, 0x73a), (0x73d, 0x73d), (0x73f, 0x741), (0x743, 0x743), (0x745, 0x745), (0x747, 0x747), (0x749, 0x74a), (0x7eb, 0x7f1), (0x7f3, 0x7f3), (0x816, 0x819),
    (0x81b, 0x823), (0x825, 0x827), (0x829, 0x82d), (0x951, 0x951), (0x953, 0x954), (0xf82, 0xf83), (0xf86, 0xf87), (0x135d, 0x135f), (0x17dd, 0x17dd), (0x193a, 0x193a),
    (0x1a17, 0x1a17), (0x1a75, 0x1a7c), (0x1b6b, 0x1b6b), (0x1b6d, 0x1b73), (0x1cd0, 0x1cd2), (0x1cda, 0x1cdb), (0x1ce0, 0x1ce0), (0x1dc0, 0x1dc1), (0x1dc3, 0x1dc9), (0x1dcb, 0x1dcc),
    (0x1dd1, 0x1de6), (0x1dfe, 0x1dfe), (0x20d0, 0x20d1), (0x20d4, 0x20d7), (0x20db, 0x20dc), (0x20e1, 0x20e1), (0x20e7, 0x20e7), (0x20e9, 0x20e9), (0x20f0, 0x20f0), (0x2cef, 0x2cf1),
    (0x2de0, 0x2dff), (0xa66f, 0xa66f), (0xa67c, 0xa67d), (0xa6f0, 0xa6f1), (0xa8e0, 0xa8f1), (0xaab0, 0xaab0), (0xaab2, 0xaab3), (0xaab7, 0xaab8), (0xaabe, 0xaabf), (0xaac1, 0xaac1),
    (0xfe20, 0xfe26), (0x10a0f, 0x10a0f), (0x10a38, 0x10a38), (0x1d185, 0x1d189), (0x1d1aa, 0x1d1ad), (0x1d242, 0x1d244),
];

/// A window attached later reads the file of a picture again, so it stays a while after its picture.
const KEPT: Duration = Duration::from_secs(2);

/// Another screen, no cursor, no new line at the end of a row, clicks and the wheel by cell, and the title put aside. Then all of it back.
const OURS: &str = "\x1b[?1049h\x1b[?25l\x1b[?7l\x1b[?1000h\x1b[?1006h\x1b[22;2t";
const BACK: &str = "\x1b[0m\x1b[23;2t\x1b[?1006l\x1b[?1000l\x1b[?7h\x1b[?25h\x1b[?1049l";

fn mark(mut n: usize) -> Option<char> {
    for (from, to) in MARKS {
        let count = (to - from + 1) as usize;
        if n < count {
            return char::from_u32(from + n as u32);
        }
        n -= count;
    }
    None
}

/// The characters for a part of one row of a picture. Those after the first go on from it, and are asked for as a repeat, which is short.
pub fn place(id: u32, row: usize, from: usize, to: usize) -> String {
    let count = to.saturating_sub(from);
    // Behind column 297 there is no mark, and a part that starts there stays blank.
    let (Some(row), Some(column), 1..) = (mark(row), mark(from), count) else { return " ".repeat(count) };
    let mut out = format!("\x1b[38;2;{};{};{}m{PLACE}{row}{column}", id >> 16 & 255, id >> 8 & 255, id & 255);
    if count > 1 {
        out.push(PLACE);
    }
    if count > 2 {
        out += &format!("\x1b[{}b", count - 2);
    }
    out + "\x1b[0m"
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let group = |part: &[u8]| {
        let bits = (0..3).fold(0, |bits, i| bits << 8 | part.get(i).copied().unwrap_or(0) as usize);
        std::array::from_fn::<char, 4, _>(|i| if i <= part.len() { LETTERS[bits >> (18 - 6 * i) & 63] as char } else { '=' })
    };
    bytes.chunks(3).flat_map(group).collect()
}

/// What has to be put back, whoever ends the program.
struct Held {
    tty: File,
    keys: Keys,
    folder: PathBuf,
    shown: Vec<u32>,
    old: Vec<(Instant, PathBuf)>,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);

fn held() -> MutexGuard<'static, Option<Held>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The terminal as it was before, and no file left. Nothing is written after that.
fn leave() {
    let mut held = held();
    let Some(mut all) = held.take() else { return };
    let gone: String = all.shown.iter().map(|id| delete(*id)).collect();
    let _ = all.tty.write_all((gone + BACK).as_bytes());
    mac::set_keys(all.tty.as_raw_fd(), &all.keys);
    let _ = fs::remove_dir_all(&all.folder);
}

fn delete(id: u32) -> String {
    format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\")
}

pub enum In {
    /// A letter, or the sequence that a terminal sends for a key.
    Key(String),
    /// The button, and the column and the row, both from 0.
    Press(u32, usize, usize),
}

#[derive(Clone, Copy, PartialEq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    /// A cell in pixels.
    pub cell: (usize, usize),
}

/// It is left when this goes, also in a panic.
pub struct Tty {
    tty: File,
    buf: Vec<u8>,
    next: u32,
    pub size: Size,
    /// Whether it shows pictures that characters stand for.
    pub shows: bool,
}

impl Drop for Tty {
    fn drop(&mut self) {
        leave();
    }
}

impl Tty {
    pub fn open() -> Result<Tty, String> {
        let open = || File::options().read(true).write(true).open("/dev/tty");
        let failed = |error| format!("no terminal: {error}");
        let (tty, second) = (open().map_err(failed)?, open().map_err(failed)?);
        let keys = mac::raw_keys(tty.as_raw_fd()).ok_or("this terminal gives no single keys")?;
        let folder = std::env::temp_dir().join(format!("page-engine-{}", std::process::id()));
        *held() = Some(Held { tty: second, keys, folder: folder.clone(), shown: Vec::new(), old: Vec::new() });
        mac::note_signals();
        // It also ends a page that takes long to load.
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_millis(50));
            let number = mac::STOP.load(Relaxed);
            if number != 0 {
                leave();
                std::process::exit(128 + number);
            }
        });
        let size = Size { cols: 80, rows: 24, cell: (8, 16) };
        let mut out = Tty { tty, buf: Vec::new(), next: 1, size, shows: false };
        out.shows = out.measure(Duration::from_secs(2));
        if out.shows {
            // One of a dead program with the same number may be there.
            let _ = fs::remove_dir_all(&folder);
            DirBuilder::new().mode(0o700).create(&folder).map_err(|error| format!("no folder for the pictures: {error}"))?;
        }
        out.write(OURS);
        Ok(out)
    }

    /// Asks for the size, and returns whether the terminal shows pictures. Every terminal answers the last question, and that ends the wait for one
    /// that ignores the others.
    pub fn measure(&mut self, most: Duration) -> bool {
        self.write("\x1b[16t\x1b_Ga=q,U=1,i=1,s=1,v=1,f=24;AAAA\x1b\\\x1b[c");
        let until = Instant::now() + most;
        while find(&self.buf, b"\x1b[?", b"c").is_none() && Instant::now() < until && self.wait(50) {}
        // Only the answers go: the user may be typing.
        let mut take = |from: &[u8], to: &[u8]| find(&self.buf, from, to).map(|part| String::from_utf8_lossy(&self.buf.drain(part).collect::<Vec<u8>>()).into_owned());
        let cell = take(b"\x1b[6;", b"t").and_then(|text| {
            let (high, wide) = text[4..text.len() - 1].split_once(';')?;
            Some((wide.parse().ok()?, high.parse().ok()?))
        });
        let shows = take(b"\x1b_G", b"\x1b\\").is_some_and(|text| text.starts_with("\x1b_Gi=1;OK"));
        take(b"\x1b[?", b"c");
        let [rows, cols, wide, high] = mac::window(self.tty.as_raw_fd()).map(usize::from);
        if rows > 0 && cols > 0 {
            (self.size.cols, self.size.rows) = (cols, rows.max(2));
        }
        // ph gives 0 pixels for the window, so that is only for a terminal that does not know the first question.
        let cell = cell.or((wide > 0 && high > 0).then(|| (wide / cols.max(1), high / rows.max(1)))).filter(|(wide, high): &(usize, usize)| *wide > 0 && *high > 0);
        self.size.cell = cell.unwrap_or(self.size.cell);
        shows && cell.is_some()
    }

    pub fn write(&self, text: &str) {
        if let Some(all) = held().as_mut() {
            let _ = all.tty.write_all(text.as_bytes());
        }
    }

    /// Hands over a picture as wide as the window, with what each of its rows says for ph, and returns its number.
    pub fn send(&mut self, pixels: &[u8], words: &str) -> Result<u32, String> {
        let mut held = held();
        let all = held.as_mut().ok_or("the terminal is gone")?;
        let (id, Size { cols, cell: (wide, high), .. }) = (self.next, self.size);
        self.next += 1;
        let path = all.folder.join(format!("{id}.rgba"));
        // The file comes first, because ph says nothing of one that is not there.
        fs::write(&path, pixels).map_err(|error| format!("cannot write a picture: {error}"))?;
        all.shown.push(id);
        let name = base64(path.as_os_str().as_encoded_bytes());
        let (wide, high, words) = (wide * cols, high * ROWS, base64(words.as_bytes()));
        let text = format!("\x1b_Ga=T,U=1,t=f,f=32,s={wide},v={high},i={id},c={cols},r={ROWS},q=2;{name}\x1b\\\x1b_ph;{id};{words}\x1b\\");
        let _ = all.tty.write_all(text.as_bytes());
        Ok(id)
    }

    /// Takes a picture away that no character stands for any more.
    pub fn forget(&mut self, id: u32) {
        if let Some(all) = held().as_mut() {
            let _ = all.tty.write_all(delete(id).as_bytes());
            all.shown.retain(|shown| *shown != id);
            all.old.push((Instant::now(), all.folder.join(format!("{id}.rgba"))));
        }
    }

    /// Removes the files whose pictures are gone long enough.
    pub fn tidy(&self) {
        if let Some(all) = held().as_mut() {
            all.old.retain(|(since, path)| since.elapsed() < KEPT || fs::remove_file(path).is_err() && path.exists());
        }
    }

    /// Waits for keys so many milliseconds. False when the terminal is gone.
    pub fn wait(&mut self, millis: u64) -> bool {
        if !mac::is_ready(self.tty.as_raw_fd(), millis) {
            return true;
        }
        let mut bytes = [0; 4096];
        match self.tty.read(&mut bytes) {
            Ok(count) if count > 0 => self.buf.extend_from_slice(&bytes[..count]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            _ => return false,
        }
        true
    }

    /// The next key or click of what came in. What is not whole yet stays.
    pub fn next(&mut self) -> Option<In> {
        loop {
            let first = *self.buf.first()?;
            if first != 0x1b {
                let count = match first {
                    0xf0.. => 4,
                    0xe0.. => 3,
                    0xc0.. => 2,
                    _ => 1,
                };
                if self.buf.len() < count {
                    return None;
                }
                return Some(In::Key(self.cut(count)));
            }
            // An ESC with nothing after it is the key, or a sequence that came in two pieces.
            if self.buf.len() == 1 || self.buf == b"\x1bO" {
                let had = self.buf.len();
                self.wait(100);
                if self.buf.len() == had {
                    self.buf.clear();
                    return Some(In::Key("\x1b".into()));
                }
            }
            match self.buf[1] {
                b'[' => {
                    let end = self.buf[2..].iter().position(|c| (0x40..=0x7e).contains(c))?;
                    let text = self.cut(end + 3);
                    let Some(mouse) = text.strip_prefix("\x1b[<") else { return Some(In::Key(text)) };
                    let numbers: Vec<usize> = mouse[..mouse.len() - 1].split(';').filter_map(|n| n.parse().ok()).collect();
                    if let [button, x, y] = numbers[..]
                        && mouse.ends_with('M')
                    {
                        return Some(In::Press(button as u32, x.saturating_sub(1), y.saturating_sub(1)));
                    }
                }
                b'O' => return Some(In::Key(self.cut(3).replace('O', "["))),
                // The terminal answers something late. Nobody typed that.
                b'_' => {
                    let end = find(&self.buf, b"\x1b_", b"\x1b\\")?.end;
                    self.buf.drain(..end);
                }
                _ => return Some(In::Key(self.cut(1))),
            }
        }
    }

    fn cut(&mut self, count: usize) -> String {
        String::from_utf8_lossy(&self.buf.drain(..count).collect::<Vec<u8>>()).into_owned()
    }
}

/// Where the first part is that begins and ends so.
fn find(bytes: &[u8], from: &[u8], to: &[u8]) -> Option<std::ops::Range<usize>> {
    let position = |bytes: &[u8], word: &[u8]| bytes.windows(word.len()).position(|part| part == word);
    let start = position(bytes, from)?;
    let inside = start + from.len();
    Some(start..inside + position(&bytes[inside..], to)? + to.len())
}
