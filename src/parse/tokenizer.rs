//! The tokenizer of the HTML standard, section 13.2.5: one match arm for each state, in the order of the standard.
//!
//! Parse errors are not reported, so some states only pass a character on.

use std::borrow::Cow;
use std::collections::HashSet;
use std::mem::take;

use super::entities::ENTITIES;

macro_rules! states {
    ($($state:ident $name:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum State { $($state),* }

        impl State {
            /// By the name the standard gives it, as the test sets do.
            pub fn from_name(name: &str) -> Option<State> {
                match name { $($name => Some(State::$state),)* _ => None }
            }
        }
    };
}

states! {
    Data "Data state",
    Rcdata "RCDATA state",
    Rawtext "RAWTEXT state",
    ScriptData "Script data state",
    Plaintext "PLAINTEXT state",
    TagOpen "Tag open state",
    EndTagOpen "End tag open state",
    TagName "Tag name state",
    RcdataLessThan "RCDATA less-than sign state",
    RcdataEndTagOpen "RCDATA end tag open state",
    RcdataEndTagName "RCDATA end tag name state",
    RawtextLessThan "RAWTEXT less-than sign state",
    RawtextEndTagOpen "RAWTEXT end tag open state",
    RawtextEndTagName "RAWTEXT end tag name state",
    ScriptDataLessThan "Script data less-than sign state",
    ScriptDataEndTagOpen "Script data end tag open state",
    ScriptDataEndTagName "Script data end tag name state",
    ScriptDataEscapeStart "Script data escape start state",
    ScriptDataEscapeStartDash "Script data escape start dash state",
    ScriptDataEscaped "Script data escaped state",
    ScriptDataEscapedDash "Script data escaped dash state",
    ScriptDataEscapedDashDash "Script data escaped dash dash state",
    ScriptDataEscapedLessThan "Script data escaped less-than sign state",
    ScriptDataEscapedEndTagOpen "Script data escaped end tag open state",
    ScriptDataEscapedEndTagName "Script data escaped end tag name state",
    ScriptDataDoubleEscapeStart "Script data double escape start state",
    ScriptDataDoubleEscaped "Script data double escaped state",
    ScriptDataDoubleEscapedDash "Script data double escaped dash state",
    ScriptDataDoubleEscapedDashDash "Script data double escaped dash dash state",
    ScriptDataDoubleEscapedLessThan "Script data double escaped less-than sign state",
    ScriptDataDoubleEscapeEnd "Script data double escape end state",
    BeforeAttributeName "Before attribute name state",
    AttributeName "Attribute name state",
    AfterAttributeName "After attribute name state",
    BeforeAttributeValue "Before attribute value state",
    AttributeValueDoubleQuoted "Attribute value (double-quoted) state",
    AttributeValueSingleQuoted "Attribute value (single-quoted) state",
    AttributeValueUnquoted "Attribute value (unquoted) state",
    AfterAttributeValueQuoted "After attribute value (quoted) state",
    SelfClosingStartTag "Self-closing start tag state",
    BogusComment "Bogus comment state",
    MarkupDeclarationOpen "Markup declaration open state",
    CommentStart "Comment start state",
    CommentStartDash "Comment start dash state",
    Comment "Comment state",
    CommentLessThan "Comment less-than sign state",
    CommentLessThanBang "Comment less-than sign bang state",
    CommentLessThanBangDash "Comment less-than sign bang dash state",
    CommentLessThanBangDashDash "Comment less-than sign bang dash dash state",
    CommentEndDash "Comment end dash state",
    CommentEnd "Comment end state",
    CommentEndBang "Comment end bang state",
    Doctype "DOCTYPE state",
    BeforeDoctypeName "Before DOCTYPE name state",
    DoctypeName "DOCTYPE name state",
    AfterDoctypeName "After DOCTYPE name state",
    AfterDoctypePublicKeyword "After DOCTYPE public keyword state",
    BeforeDoctypePublicId "Before DOCTYPE public identifier state",
    DoctypePublicIdDoubleQuoted "DOCTYPE public identifier (double-quoted) state",
    DoctypePublicIdSingleQuoted "DOCTYPE public identifier (single-quoted) state",
    AfterDoctypePublicId "After DOCTYPE public identifier state",
    BetweenDoctypePublicAndSystemIds "Between DOCTYPE public and system identifiers state",
    AfterDoctypeSystemKeyword "After DOCTYPE system keyword state",
    BeforeDoctypeSystemId "Before DOCTYPE system identifier state",
    DoctypeSystemIdDoubleQuoted "DOCTYPE system identifier (double-quoted) state",
    DoctypeSystemIdSingleQuoted "DOCTYPE system identifier (single-quoted) state",
    AfterDoctypeSystemId "After DOCTYPE system identifier state",
    BogusDoctype "Bogus DOCTYPE state",
    CdataSection "CDATA section state",
    CdataSectionBracket "CDATA section bracket state",
    CdataSectionEnd "CDATA section end state",
    InstructionOpen "Processing instruction open state",
    InstructionTarget "Processing instruction target state",
    AfterInstructionTarget "After processing instruction target state",
    InstructionData "Processing instruction data state",
    InstructionQuestionable "Processing instruction questionable state",
    CharacterReference "Character reference state",
    NamedCharacterReference "Named character reference state",
    AmbiguousAmpersand "Ambiguous ampersand state",
    NumericCharacterReference "Numeric character reference state",
    HexadecimalReferenceStart "Hexadecimal character reference start state",
    HexadecimalReference "Hexadecimal character reference state",
    DecimalReference "Decimal character reference state",
    NumericReferenceEnd "Numeric character reference end state",
}

#[derive(Clone, Default, Debug)]
pub struct Tag {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub self_closing: bool,
}

/// None is "missing" in the standard, which is not the same as empty.
#[derive(Clone, Default, Debug)]
pub struct Doctype {
    pub name: Option<String>,
    pub public: Option<String>,
    pub system: Option<String>,
    pub force_quirks: bool,
}

#[derive(Clone, Debug)]
pub enum Token {
    Doctype(Doctype),
    Start(Tag),
    End(Tag),
    Comment(String),
    /// A processing instruction: its target and its data.
    Instruction(String, String),
    /// All characters up to the next token of another kind.
    Text(String),
    Eof,
}

/// The input as the standard wants it before the first state sees it: every line ends in a single newline.
pub fn normalize(input: &str) -> Cow<'_, str> {
    if input.contains('\r') { input.replace("\r\n", "\n").replace('\r', "\n").into() } else { input.into() }
}

pub struct Tokenizer<'a> {
    input: &'a str,
    pos: usize,
    /// Where the current character starts, to read it again.
    last: usize,
    /// The tree builder switches it after some start tags.
    pub state: State,
    /// The adjusted current node is not HTML, so `<![CDATA[` opens a section. The tree builder keeps it up to date.
    pub foreign: bool,
    /// The name of the last start tag. Only its end tag closes a raw text element.
    pub last_start: String,
    /// Characters not handed out yet, and the token that comes after them.
    text: String,
    queued: Option<Token>,
    tag: Tag,
    is_end_tag: bool,
    comment: String,
    doctype: Doctype,
    /// The target and the data of a processing instruction.
    instruction: (String, String),
    /// The temporary buffer of the standard.
    buffer: String,
    /// Where a character reference goes back to, and its number so far.
    return_state: State,
    code: u32,
}

/// ASCII white space without the carriage return, which normalize() has taken out.
macro_rules! space {
    () => {
        '\t' | '\n' | '\x0C' | ' '
    };
}

/// What the standard puts in the place of a NUL.
const REPLACEMENT: char = char::REPLACEMENT_CHARACTER;

/// Copies up to the next of the given ASCII characters or a NUL, so that long runs do not go through the states.
fn copy_run(input: &str, pos: &mut usize, stops: &[u8], out: &mut String) {
    let rest = &input[*pos..];
    let run = rest.bytes().position(|b| b == 0 || stops.contains(&b)).unwrap_or(rest.len());
    out.push_str(&rest[..run]);
    *pos += run;
}

/// The first attribute of a name wins. A set, because a hostile tag may have 100,000 of them.
fn drop_repeated(attrs: &mut Vec<(String, String)>) {
    if attrs.len() > 1 {
        let mut seen = HashSet::new();
        let first: Vec<bool> = attrs.iter().map(|(name, _)| seen.insert(name.as_str())).collect();
        let mut first = first.iter();
        attrs.retain(|_| *first.next().unwrap());
    }
}

/// What numeric references from 0x80 to 0x9F mean: windows-1252. A zero stays as it is.
const WINDOWS_1252: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017D, 0, 0,
    0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

/// The longest name of the table that the text starts with, and the characters it stands for.
fn find_entity(text: &str) -> Option<(&'static str, &'static str)> {
    let (mut range, mut found) = (ENTITIES, None);
    for (i, &byte) in text.as_bytes().iter().enumerate() {
        // A name that has ended sorts before all that go on.
        let at = |name: &str| name.as_bytes().get(i).copied().unwrap_or(0);
        range = &range[range.partition_point(|(name, _)| at(name) < byte)..];
        range = &range[..range.partition_point(|(name, _)| at(name) == byte)];
        match range.first() {
            Some(first) if first.0.len() == i + 1 => found = Some(*first),
            Some(_) => {}
            None => break,
        }
    }
    found
}

impl<'a> Tokenizer<'a> {
    pub fn new(input: &'a str, state: State) -> Self {
        Tokenizer {
            input,
            pos: 0,
            last: 0,
            state,
            foreign: false,
            last_start: String::new(),
            text: String::new(),
            queued: None,
            tag: Tag::default(),
            is_end_tag: false,
            comment: String::new(),
            doctype: Doctype::default(),
            instruction: Default::default(),
            buffer: String::new(),
            return_state: State::Data,
            code: 0,
        }
    }

    /// How far it has read.
    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn next(&mut self) -> Token {
        if let Some(token) = self.queued.take() {
            return token;
        }
        loop {
            if let Some(token) = self.step() {
                if self.text.is_empty() {
                    return token;
                }
                self.queued = Some(token);
                return Token::Text(take(&mut self.text));
            }
        }
    }

    fn consume(&mut self) -> Option<char> {
        self.last = self.pos;
        let c = self.input[self.pos..].chars().next()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    /// "Reconsume in": the next state reads the current character again.
    fn again(&mut self, state: State) {
        self.pos = self.last;
        self.state = state;
    }

    /// Takes the next characters if they are these, in any case.
    fn eat(&mut self, expected: &str) -> bool {
        let found = self.input.as_bytes()[self.pos..].get(..expected.len());
        let found = found.is_some_and(|bytes| bytes.eq_ignore_ascii_case(expected.as_bytes()));
        if found {
            self.pos += expected.len();
        }
        found
    }

    /// The end of the input leaves the token at hand behind.
    fn eof(&mut self) -> Option<Token> {
        self.state = State::Data;
        Some(Token::Eof)
    }

    fn start_tag(&mut self, is_end_tag: bool) {
        self.tag = Tag::default();
        self.is_end_tag = is_end_tag;
    }

    fn emit_tag(&mut self) -> Option<Token> {
        self.state = State::Data;
        let mut tag = take(&mut self.tag);
        drop_repeated(&mut tag.attrs);
        if self.is_end_tag {
            return Some(Token::End(tag));
        }
        self.last_start.clone_from(&tag.name);
        Some(Token::Start(tag))
    }

    fn new_attribute(&mut self) {
        self.tag.attrs.push(Default::default());
    }

    /// The attribute at hand. A test may start inside one, so it is made if there is none.
    fn attribute(&mut self) -> &mut (String, String) {
        if self.tag.attrs.is_empty() {
            self.new_attribute();
        }
        self.tag.attrs.last_mut().unwrap()
    }

    /// Adds to the attribute value up to the next of these characters.
    fn value_run(&mut self, c: char, stops: &[u8]) {
        let (input, mut pos) = (self.input, self.pos);
        let value = &mut self.attribute().1;
        value.push(c);
        copy_run(input, &mut pos, stops, value);
        self.pos = pos;
    }

    fn reference_in(&mut self, return_state: State) {
        self.return_state = return_state;
        self.state = State::CharacterReference;
    }

    fn emit_comment(&mut self) -> Option<Token> {
        self.state = State::Data;
        Some(Token::Comment(take(&mut self.comment)))
    }

    fn emit_doctype(&mut self, force_quirks: bool) -> Option<Token> {
        self.state = State::Data;
        self.doctype.force_quirks |= force_quirks;
        Some(Token::Doctype(take(&mut self.doctype)))
    }

    fn bogus_doctype(&mut self) {
        self.doctype.force_quirks = true;
        self.again(State::BogusDoctype);
    }

    fn public_id(&mut self, state: State) {
        self.doctype.public = Some(String::new());
        self.state = state;
    }

    fn system_id(&mut self, state: State) {
        self.doctype.system = Some(String::new());
        self.state = state;
    }

    /// The end tag open state of RCDATA, RAWTEXT and the two kinds of script data.
    fn raw_end_tag_open(&mut self, c: Option<char>, name_state: State, home: State) {
        if c.is_some_and(|c| c.is_ascii_alphabetic()) {
            self.start_tag(true);
            self.buffer.clear();
            self.again(name_state);
        } else {
            self.text.push_str("</");
            self.again(home);
        }
    }

    /// The end tag name state of the same four. If it is not the right end tag, all of it was text.
    fn raw_end_tag_name(&mut self, c: Option<char>, home: State) -> Option<Token> {
        let appropriate = self.tag.name == self.last_start && !self.last_start.is_empty();
        match c {
            Some(space!()) if appropriate => self.state = State::BeforeAttributeName,
            Some('/') if appropriate => self.state = State::SelfClosingStartTag,
            Some('>') if appropriate => return self.emit_tag(),
            Some(c) if c.is_ascii_alphabetic() => {
                self.tag.name.push(c.to_ascii_lowercase());
                self.buffer.push(c);
            }
            _ => {
                self.text.push_str("</");
                self.text.push_str(&self.buffer);
                self.again(home);
            }
        }
        None
    }

    /// A character of text in a state where a NUL is replaced, and all like it up to the next stop.
    fn text_run(&mut self, c: char, stops: &[u8]) {
        self.text.push(if c == '\0' { REPLACEMENT } else { c });
        copy_run(self.input, &mut self.pos, stops, &mut self.text);
    }

    /// The double escape start and end states: the word "script" after the tag opener changes the level.
    fn double_escape(&mut self, c: Option<char>, if_script: State, otherwise: State) {
        match c {
            Some(c @ (space!() | '/' | '>')) => {
                self.text.push(c);
                self.state = if self.buffer == "script" { if_script } else { otherwise };
            }
            Some(c) if c.is_ascii_alphabetic() => {
                self.text.push(c);
                self.buffer.push(c.to_ascii_lowercase());
            }
            _ => self.again(otherwise),
        }
    }

    /// "Convert the temporary buffer to a comment", for an instruction without a valid target.
    fn bogus_instruction(&mut self) {
        self.comment = format!("?{}", self.buffer);
        self.again(State::BogusComment);
    }

    fn emit_instruction(&mut self) -> Option<Token> {
        self.state = State::Data;
        let (target, data) = take(&mut self.instruction);
        Some(Token::Instruction(target, data))
    }

    /// "Flush code points consumed as a character reference", then go back to where it stood.
    fn end_reference(&mut self, again: bool) {
        let buffer = take(&mut self.buffer);
        if self.in_attribute() { &mut self.attribute().1 } else { &mut self.text }.push_str(&buffer);
        if again {
            self.pos = self.last;
        }
        self.state = self.return_state;
    }

    fn in_attribute(&self) -> bool {
        matches!(
            self.return_state,
            State::AttributeValueDoubleQuoted | State::AttributeValueSingleQuoted | State::AttributeValueUnquoted
        )
    }

    /// One turn of the state machine.
    fn step(&mut self) -> Option<Token> {
        let c = self.consume();
        match self.state {
            State::Data => match c {
                Some('&') => {
                    self.return_state = State::Data;
                    self.state = State::CharacterReference;
                }
                Some('<') => self.state = State::TagOpen,
                Some(c) => {
                    // A NUL goes on as it is. The tree builder knows what to do with it.
                    self.text.push(c);
                    copy_run(self.input, &mut self.pos, b"&<", &mut self.text);
                }
                None => return self.eof(),
            },
            State::Plaintext => match c {
                Some('\0') => self.text.push(REPLACEMENT),
                Some(c) => {
                    self.text.push(c);
                    copy_run(self.input, &mut self.pos, b"", &mut self.text);
                }
                None => return self.eof(),
            },
            State::TagOpen => match c {
                Some('!') => self.state = State::MarkupDeclarationOpen,
                Some('/') => self.state = State::EndTagOpen,
                Some('a'..='z' | 'A'..='Z') => {
                    self.start_tag(false);
                    self.again(State::TagName);
                }
                Some('?') => {
                    self.buffer.clear();
                    self.state = State::InstructionOpen;
                }
                _ => {
                    self.text.push('<');
                    self.again(State::Data);
                }
            },
            State::EndTagOpen => match c {
                Some('a'..='z' | 'A'..='Z') => {
                    self.start_tag(true);
                    self.again(State::TagName);
                }
                Some('>') => self.state = State::Data,
                None => {
                    self.text.push_str("</");
                    self.state = State::Data;
                }
                Some(_) => {
                    self.comment.clear();
                    self.again(State::BogusComment);
                }
            },
            State::TagName => match c {
                Some(space!()) => self.state = State::BeforeAttributeName,
                Some('/') => self.state = State::SelfClosingStartTag,
                Some('>') => return self.emit_tag(),
                Some('\0') => self.tag.name.push(REPLACEMENT),
                Some(c) => self.tag.name.push(c.to_ascii_lowercase()),
                None => return self.eof(),
            },
            State::BeforeAttributeName => match c {
                Some(space!()) => {}
                Some('/' | '>') | None => self.again(State::AfterAttributeName),
                Some('=') => {
                    self.new_attribute();
                    self.attribute().0.push('=');
                    self.state = State::AttributeName;
                }
                Some(_) => {
                    self.new_attribute();
                    self.again(State::AttributeName);
                }
            },
            State::AttributeName => match c {
                Some(space!() | '/' | '>') | None => self.again(State::AfterAttributeName),
                Some('=') => self.state = State::BeforeAttributeValue,
                Some('\0') => self.attribute().0.push(REPLACEMENT),
                Some(c) => self.attribute().0.push(c.to_ascii_lowercase()),
            },
            State::AfterAttributeName => match c {
                Some(space!()) => {}
                Some('/') => self.state = State::SelfClosingStartTag,
                Some('=') => self.state = State::BeforeAttributeValue,
                Some('>') => return self.emit_tag(),
                Some(_) => {
                    self.new_attribute();
                    self.again(State::AttributeName);
                }
                None => return self.eof(),
            },
            State::BeforeAttributeValue => match c {
                Some(space!()) => {}
                Some('"') => self.state = State::AttributeValueDoubleQuoted,
                Some('\'') => self.state = State::AttributeValueSingleQuoted,
                Some('>') => return self.emit_tag(),
                _ => self.again(State::AttributeValueUnquoted),
            },
            State::AttributeValueDoubleQuoted => match c {
                Some('"') => self.state = State::AfterAttributeValueQuoted,
                Some('&') => self.reference_in(State::AttributeValueDoubleQuoted),
                Some('\0') => self.value_run(REPLACEMENT, b"\"&"),
                Some(c) => self.value_run(c, b"\"&"),
                None => return self.eof(),
            },
            State::AttributeValueSingleQuoted => match c {
                Some('\'') => self.state = State::AfterAttributeValueQuoted,
                Some('&') => self.reference_in(State::AttributeValueSingleQuoted),
                Some('\0') => self.value_run(REPLACEMENT, b"'&"),
                Some(c) => self.value_run(c, b"'&"),
                None => return self.eof(),
            },
            State::AttributeValueUnquoted => match c {
                Some(space!()) => self.state = State::BeforeAttributeName,
                Some('&') => self.reference_in(State::AttributeValueUnquoted),
                Some('>') => return self.emit_tag(),
                Some('\0') => self.attribute().1.push(REPLACEMENT),
                Some(c) => self.attribute().1.push(c),
                None => return self.eof(),
            },
            State::AfterAttributeValueQuoted => match c {
                Some(space!()) => self.state = State::BeforeAttributeName,
                Some('/') => self.state = State::SelfClosingStartTag,
                Some('>') => return self.emit_tag(),
                Some(_) => self.again(State::BeforeAttributeName),
                None => return self.eof(),
            },
            State::SelfClosingStartTag => match c {
                Some('>') => {
                    self.tag.self_closing = true;
                    return self.emit_tag();
                }
                Some(_) => self.again(State::BeforeAttributeName),
                None => return self.eof(),
            },
            State::BogusComment => match c {
                Some('>') | None => return self.emit_comment(),
                Some('\0') => self.comment.push(REPLACEMENT),
                Some(c) => self.comment.push(c),
            },
            State::MarkupDeclarationOpen => {
                self.pos = self.last;
                self.comment.clear();
                if self.eat("--") {
                    self.state = State::CommentStart;
                } else if self.eat("DOCTYPE") {
                    self.doctype = Doctype::default();
                    self.state = State::Doctype;
                } else if self.input[self.pos..].starts_with("[CDATA[") {
                    if !self.text.is_empty() {
                        // The text before it can open an element, and then `foreign` is out of date. So it goes first.
                        return Some(Token::Text(take(&mut self.text)));
                    }
                    self.pos += "[CDATA[".len();
                    if self.foreign {
                        self.state = State::CdataSection;
                    } else {
                        self.comment.push_str("[CDATA[");
                        self.state = State::BogusComment;
                    }
                } else {
                    self.state = State::BogusComment;
                }
            }
            State::CommentStart => match c {
                Some('-') => self.state = State::CommentStartDash,
                Some('>') => return self.emit_comment(),
                _ => self.again(State::Comment),
            },
            State::CommentStartDash => match c {
                Some('-') => self.state = State::CommentEnd,
                Some('>') | None => return self.emit_comment(),
                Some(_) => {
                    self.comment.push('-');
                    self.again(State::Comment);
                }
            },
            State::Comment => match c {
                Some('<') => {
                    self.comment.push('<');
                    self.state = State::CommentLessThan;
                }
                Some('-') => self.state = State::CommentEndDash,
                Some('\0') => self.comment.push(REPLACEMENT),
                Some(c) => {
                    self.comment.push(c);
                    copy_run(self.input, &mut self.pos, b"<-", &mut self.comment);
                }
                None => return self.emit_comment(),
            },
            State::CommentLessThan => match c {
                Some('!') => {
                    self.comment.push('!');
                    self.state = State::CommentLessThanBang;
                }
                Some('<') => self.comment.push('<'),
                _ => self.again(State::Comment),
            },
            State::CommentLessThanBang => match c {
                Some('-') => self.state = State::CommentLessThanBangDash,
                _ => self.again(State::Comment),
            },
            State::CommentLessThanBangDash => match c {
                Some('-') => self.state = State::CommentLessThanBangDashDash,
                _ => self.again(State::CommentEndDash),
            },
            State::CommentLessThanBangDashDash => self.again(State::CommentEnd),
            State::CommentEndDash => match c {
                Some('-') => self.state = State::CommentEnd,
                Some(_) => {
                    self.comment.push('-');
                    self.again(State::Comment);
                }
                None => return self.emit_comment(),
            },
            State::CommentEnd => match c {
                Some('>') | None => return self.emit_comment(),
                Some('!') => self.state = State::CommentEndBang,
                Some('-') => self.comment.push('-'),
                Some(_) => {
                    self.comment.push_str("--");
                    self.again(State::Comment);
                }
            },
            State::CommentEndBang => match c {
                Some('-') => {
                    self.comment.push_str("--!");
                    self.state = State::CommentEndDash;
                }
                Some('>') | None => return self.emit_comment(),
                Some(_) => {
                    self.comment.push_str("--!");
                    self.again(State::Comment);
                }
            },
            State::Doctype => match c {
                Some(space!()) => self.state = State::BeforeDoctypeName,
                Some(_) => self.again(State::BeforeDoctypeName),
                None => return self.emit_doctype(true),
            },
            State::BeforeDoctypeName => match c {
                Some(space!()) => {}
                Some('>') | None => return self.emit_doctype(true),
                Some(_) => {
                    self.doctype.name = Some(String::new());
                    self.again(State::DoctypeName);
                }
            },
            State::DoctypeName => match c {
                Some(space!()) => self.state = State::AfterDoctypeName,
                Some('>') => return self.emit_doctype(false),
                Some(c) => {
                    let c = if c == '\0' { REPLACEMENT } else { c.to_ascii_lowercase() };
                    self.doctype.name.get_or_insert_default().push(c);
                }
                None => return self.emit_doctype(true),
            },
            State::AfterDoctypeName => match c {
                Some(space!()) => {}
                Some('>') => return self.emit_doctype(false),
                None => return self.emit_doctype(true),
                Some(_) => {
                    self.pos = self.last;
                    if self.eat("PUBLIC") {
                        self.state = State::AfterDoctypePublicKeyword;
                    } else if self.eat("SYSTEM") {
                        self.state = State::AfterDoctypeSystemKeyword;
                    } else {
                        self.bogus_doctype();
                    }
                }
            },
            // The keyword may be followed by its identifier at once, or by white space first.
            State::AfterDoctypePublicKeyword | State::BeforeDoctypePublicId => match c {
                Some(space!()) => self.state = State::BeforeDoctypePublicId,
                Some('"') => self.public_id(State::DoctypePublicIdDoubleQuoted),
                Some('\'') => self.public_id(State::DoctypePublicIdSingleQuoted),
                Some('>') | None => return self.emit_doctype(true),
                Some(_) => self.bogus_doctype(),
            },
            State::DoctypePublicIdDoubleQuoted | State::DoctypePublicIdSingleQuoted => match c {
                Some('"') if self.state == State::DoctypePublicIdDoubleQuoted => {
                    self.state = State::AfterDoctypePublicId
                }
                Some('\'') if self.state == State::DoctypePublicIdSingleQuoted => {
                    self.state = State::AfterDoctypePublicId
                }
                Some('>') | None => return self.emit_doctype(true),
                Some(c) => self.doctype.public.get_or_insert_default().push(if c == '\0' { REPLACEMENT } else { c }),
            },
            State::AfterDoctypePublicId | State::BetweenDoctypePublicAndSystemIds => match c {
                Some(space!()) => self.state = State::BetweenDoctypePublicAndSystemIds,
                Some('>') => return self.emit_doctype(false),
                Some('"') => self.system_id(State::DoctypeSystemIdDoubleQuoted),
                Some('\'') => self.system_id(State::DoctypeSystemIdSingleQuoted),
                Some(_) => self.bogus_doctype(),
                None => return self.emit_doctype(true),
            },
            State::AfterDoctypeSystemKeyword | State::BeforeDoctypeSystemId => match c {
                Some(space!()) => self.state = State::BeforeDoctypeSystemId,
                Some('"') => self.system_id(State::DoctypeSystemIdDoubleQuoted),
                Some('\'') => self.system_id(State::DoctypeSystemIdSingleQuoted),
                Some('>') | None => return self.emit_doctype(true),
                Some(_) => self.bogus_doctype(),
            },
            State::DoctypeSystemIdDoubleQuoted | State::DoctypeSystemIdSingleQuoted => match c {
                Some('"') if self.state == State::DoctypeSystemIdDoubleQuoted => {
                    self.state = State::AfterDoctypeSystemId
                }
                Some('\'') if self.state == State::DoctypeSystemIdSingleQuoted => {
                    self.state = State::AfterDoctypeSystemId
                }
                Some('>') | None => return self.emit_doctype(true),
                Some(c) => self.doctype.system.get_or_insert_default().push(if c == '\0' { REPLACEMENT } else { c }),
            },
            State::AfterDoctypeSystemId => match c {
                Some(space!()) => {}
                Some('>') => return self.emit_doctype(false),
                // Only this mistake leaves the page out of quirks mode.
                Some(_) => self.again(State::BogusDoctype),
                None => return self.emit_doctype(true),
            },
            State::BogusDoctype => match c {
                Some('>') | None => return self.emit_doctype(false),
                Some(_) => {}
            },
            State::Rcdata => match c {
                Some('&') => self.reference_in(State::Rcdata),
                Some('<') => self.state = State::RcdataLessThan,
                Some(c) => self.text_run(c, b"&<"),
                None => return self.eof(),
            },
            State::Rawtext => match c {
                Some('<') => self.state = State::RawtextLessThan,
                Some(c) => self.text_run(c, b"<"),
                None => return self.eof(),
            },
            State::RcdataLessThan => match c {
                Some('/') => self.state = State::RcdataEndTagOpen,
                _ => {
                    self.text.push('<');
                    self.again(State::Rcdata);
                }
            },
            State::RcdataEndTagOpen => self.raw_end_tag_open(c, State::RcdataEndTagName, State::Rcdata),
            State::RcdataEndTagName => return self.raw_end_tag_name(c, State::Rcdata),
            State::RawtextLessThan => match c {
                Some('/') => self.state = State::RawtextEndTagOpen,
                _ => {
                    self.text.push('<');
                    self.again(State::Rawtext);
                }
            },
            State::RawtextEndTagOpen => self.raw_end_tag_open(c, State::RawtextEndTagName, State::Rawtext),
            State::RawtextEndTagName => return self.raw_end_tag_name(c, State::Rawtext),
            State::ScriptData => match c {
                Some('<') => self.state = State::ScriptDataLessThan,
                Some(c) => self.text_run(c, b"<"),
                None => return self.eof(),
            },
            State::ScriptDataLessThan => match c {
                Some('/') => self.state = State::ScriptDataEndTagOpen,
                Some('!') => {
                    self.text.push_str("<!");
                    self.state = State::ScriptDataEscapeStart;
                }
                _ => {
                    self.text.push('<');
                    self.again(State::ScriptData);
                }
            },
            State::ScriptDataEndTagOpen => self.raw_end_tag_open(c, State::ScriptDataEndTagName, State::ScriptData),
            State::ScriptDataEndTagName => return self.raw_end_tag_name(c, State::ScriptData),
            State::ScriptDataEscapeStart => match c {
                Some('-') => {
                    self.text.push('-');
                    self.state = State::ScriptDataEscapeStartDash;
                }
                _ => self.again(State::ScriptData),
            },
            State::ScriptDataEscapeStartDash => match c {
                Some('-') => {
                    self.text.push('-');
                    self.state = State::ScriptDataEscapedDashDash;
                }
                _ => self.again(State::ScriptData),
            },
            State::ScriptDataEscaped => match c {
                Some('-') => {
                    self.text.push('-');
                    self.state = State::ScriptDataEscapedDash;
                }
                Some('<') => self.state = State::ScriptDataEscapedLessThan,
                Some(c) => self.text_run(c, b"-<"),
                None => return self.eof(),
            },
            State::ScriptDataEscapedDash => match c {
                Some('-') => {
                    self.text.push('-');
                    self.state = State::ScriptDataEscapedDashDash;
                }
                _ => self.again(State::ScriptDataEscaped),
            },
            State::ScriptDataEscapedDashDash => match c {
                Some('-') => self.text.push('-'),
                Some('>') => {
                    self.text.push('>');
                    self.state = State::ScriptData;
                }
                _ => self.again(State::ScriptDataEscaped),
            },
            State::ScriptDataEscapedLessThan => match c {
                Some('/') => self.state = State::ScriptDataEscapedEndTagOpen,
                Some('a'..='z' | 'A'..='Z') => {
                    self.buffer.clear();
                    self.text.push('<');
                    self.again(State::ScriptDataDoubleEscapeStart);
                }
                _ => {
                    self.text.push('<');
                    self.again(State::ScriptDataEscaped);
                }
            },
            State::ScriptDataEscapedEndTagOpen => {
                self.raw_end_tag_open(c, State::ScriptDataEscapedEndTagName, State::ScriptDataEscaped)
            }
            State::ScriptDataEscapedEndTagName => return self.raw_end_tag_name(c, State::ScriptDataEscaped),
            State::ScriptDataDoubleEscapeStart => {
                self.double_escape(c, State::ScriptDataDoubleEscaped, State::ScriptDataEscaped)
            }
            State::ScriptDataDoubleEscaped => match c {
                Some('-') => {
                    self.text.push('-');
                    self.state = State::ScriptDataDoubleEscapedDash;
                }
                Some('<') => {
                    self.text.push('<');
                    self.state = State::ScriptDataDoubleEscapedLessThan;
                }
                Some(c) => self.text_run(c, b"-<"),
                None => return self.eof(),
            },
            State::ScriptDataDoubleEscapedDash => match c {
                Some('-') => {
                    self.text.push('-');
                    self.state = State::ScriptDataDoubleEscapedDashDash;
                }
                _ => self.again(State::ScriptDataDoubleEscaped),
            },
            State::ScriptDataDoubleEscapedDashDash => match c {
                Some('-') => self.text.push('-'),
                Some('>') => {
                    self.text.push('>');
                    self.state = State::ScriptData;
                }
                _ => self.again(State::ScriptDataDoubleEscaped),
            },
            State::ScriptDataDoubleEscapedLessThan => match c {
                Some('/') => {
                    self.buffer.clear();
                    self.text.push('/');
                    self.state = State::ScriptDataDoubleEscapeEnd;
                }
                _ => self.again(State::ScriptDataDoubleEscaped),
            },
            State::ScriptDataDoubleEscapeEnd => {
                self.double_escape(c, State::ScriptDataEscaped, State::ScriptDataDoubleEscaped)
            }
            State::CdataSection => match c {
                Some(']') => self.state = State::CdataSectionBracket,
                Some(c) => {
                    self.text.push(c);
                    copy_run(self.input, &mut self.pos, b"]", &mut self.text);
                }
                None => return self.eof(),
            },
            State::CdataSectionBracket => match c {
                Some(']') => self.state = State::CdataSectionEnd,
                _ => {
                    self.text.push(']');
                    self.again(State::CdataSection);
                }
            },
            State::CdataSectionEnd => match c {
                Some(']') => self.text.push(']'),
                Some('>') => self.state = State::Data,
                _ => {
                    self.text.push_str("]]");
                    self.again(State::CdataSection);
                }
            },
            State::InstructionOpen => match c {
                Some('a'..='z' | 'A'..='Z' | '_') => self.again(State::InstructionTarget),
                Some(_) => self.bogus_instruction(),
                None => return self.eof(),
            },
            State::InstructionTarget => match c {
                Some(space!() | '?' | '>') => {
                    if ["xml", "xml-stylesheet"].iter().any(|t| self.buffer.eq_ignore_ascii_case(t)) {
                        self.bogus_instruction();
                    } else {
                        self.instruction = (take(&mut self.buffer), String::new());
                        self.again(State::AfterInstructionTarget);
                    }
                }
                Some(c @ ('a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_')) => self.buffer.push(c),
                Some(_) => self.bogus_instruction(),
                None => return self.eof(),
            },
            State::AfterInstructionTarget => match c {
                Some(space!()) => {}
                _ => self.again(State::InstructionData),
            },
            State::InstructionData => match c {
                Some('?') => self.state = State::InstructionQuestionable,
                Some('>') => return self.emit_instruction(),
                Some(c) => self.instruction.1.push(c),
                None => return self.eof(),
            },
            State::InstructionQuestionable => match c {
                Some('>') => return self.emit_instruction(),
                Some(_) => {
                    self.instruction.1.push('?');
                    self.again(State::InstructionData);
                }
                None => return self.eof(),
            },
            State::CharacterReference => {
                self.buffer.clear();
                self.buffer.push('&');
                match c {
                    Some(c) if c.is_ascii_alphanumeric() => self.again(State::NamedCharacterReference),
                    Some('#') => {
                        self.buffer.push('#');
                        self.state = State::NumericCharacterReference;
                    }
                    _ => self.end_reference(true),
                }
            }
            State::NumericCharacterReference => {
                self.code = 0;
                match c {
                    Some(c @ ('x' | 'X')) => {
                        self.buffer.push(c);
                        self.state = State::HexadecimalReferenceStart;
                    }
                    Some('0'..='9') => self.again(State::DecimalReference),
                    _ => self.end_reference(true),
                }
            }
            State::HexadecimalReferenceStart => match c {
                Some(c) if c.is_ascii_hexdigit() => self.again(State::HexadecimalReference),
                _ => self.end_reference(true),
            },
            State::HexadecimalReference | State::DecimalReference => {
                let base = if self.state == State::DecimalReference { 10 } else { 16 };
                match c.and_then(|c| c.to_digit(base)) {
                    Some(digit) => self.code = self.code.saturating_mul(base).saturating_add(digit),
                    None if c == Some(';') => self.state = State::NumericReferenceEnd,
                    None => self.again(State::NumericReferenceEnd),
                }
            }
            State::NumericReferenceEnd => {
                self.pos = self.last;
                let code = match self.code {
                    0x80..0xA0 if WINDOWS_1252[self.code as usize - 0x80] != 0 => {
                        WINDOWS_1252[self.code as usize - 0x80].into()
                    }
                    code => code,
                };
                // from_u32 refuses what the standard replaces too: surrogates and all above 0x10FFFF.
                let c = char::from_u32(code).filter(|&c| c != '\0').unwrap_or(REPLACEMENT);
                self.buffer = c.to_string();
                self.end_reference(false);
            }
            State::NamedCharacterReference => {
                self.pos = self.last;
                let rest = &self.input[self.pos..];
                if let Some((name, characters)) = find_entity(rest) {
                    self.pos += name.len();
                    let next = rest.as_bytes().get(name.len());
                    let goes_on = next.is_some_and(|b| *b == b'=' || b.is_ascii_alphanumeric());
                    // Old addresses such as ?a=1&copy=2 must stay as they are.
                    if self.in_attribute() && !name.ends_with(';') && goes_on {
                        self.buffer.push_str(name);
                    } else {
                        self.buffer = characters.to_string();
                    }
                    self.end_reference(false);
                } else {
                    self.end_reference(false);
                    self.state = State::AmbiguousAmpersand;
                }
            }
            State::AmbiguousAmpersand => match c {
                Some(c) if c.is_ascii_alphanumeric() => {
                    if self.in_attribute() { &mut self.attribute().1 } else { &mut self.text }.push(c);
                }
                _ => self.again(self.return_state),
            },
        }
        None
    }
}
