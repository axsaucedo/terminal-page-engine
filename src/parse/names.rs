//! Names of elements and attributes as small numbers, so that comparing two of them costs nothing.

use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Name(u32);

/// The names that the program itself speaks of have the same number in every tree. More are added as they are needed.
macro_rules! names {
    ($($name:ident $text:literal,)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        enum Number { $($name,)* }
        $(#[allow(dead_code)] pub const $name: Name = Name(Number::$name as u32);)*
        const KNOWN: &[&str] = &[$($text,)*];
    };
}

names! {
    A "a", ABBR "abbr", ACTION "action", ADDRESS "address", ALIGN "align", ALINK "alink", ALT "alt",
    ANNOTATION_XML "annotation-xml", APPLET "applet", AREA "area", ARTICLE "article", ASIDE "aside", AUDIO "audio",
    B "b",
    BACKGROUND "background", BASE "base", BASEFONT "basefont", BDI "bdi", BDO "bdo", BGCOLOR "bgcolor",
    BGSOUND "bgsound", BIG "big", BLOCKQUOTE "blockquote", BODY "body", BORDER "border", BR "br", BUTTON "button",
    CANVAS "canvas", CAPTION "caption", CELLPADDING "cellpadding", CELLSPACING "cellspacing", CENTER "center",
    CHECKED "checked", CITE "cite", CLASS "class", CODE "code", COL "col", COLGROUP "colgroup", COLOR "color",
    COLS "cols", COLSPAN "colspan", CONTENT "content", DATALIST "datalist", DD "dd", DEL "del", DESC "desc", DETAILS "details",
    DFN "dfn", DIALOG "dialog", DIR "dir", DISABLED "disabled", DIV "div", DL "dl", DT "dt", EM "em", EMBED "embed",
    ENCODING "encoding", FACE "face", FIELDSET "fieldset", FIGCAPTION "figcaption", FIGURE "figure", FONT "font",
    FOOTER "footer", FOR "for", FORM "form", FRAME "frame", FRAMESET "frameset", H1 "h1", H2 "h2", H3 "h3", H4 "h4",
    H5 "h5", H6 "h6", HEAD "head", HEADER "header", HEIGHT "height", HGROUP "hgroup", HIDDEN "hidden", HR "hr",
    HREF "href", HSPACE "hspace", HTML "html", I "i", ID "id", IFRAME "iframe", IMAGE "image", IMG "img",
    INPUT "input", INS "ins", KBD "kbd", KEYGEN "keygen", LABEL "label", LANG "lang", LEGEND "legend", LI "li",
    LINK "link", LISTING "listing", MAIN "main", MALIGNMARK "malignmark", MAP "map", MARK "mark", MARQUEE "marquee",
    MATH "math", MEDIA "media", MENU "menu", META "meta", MGLYPH "mglyph", MI "mi", MN "mn", MO "mo", MS "ms",
    MTEXT "mtext", NAME "name", NAV "nav", NOBR "nobr", NOEMBED "noembed", NOFRAMES "noframes", NOSCRIPT "noscript",
    NOWRAP "nowrap", OBJECT "object", OL "ol", OPEN "open", OPTGROUP "optgroup", OPTION "option", OUTPUT "output",
    P "p", PARAM "param", PICTURE "picture", PLACEHOLDER "placeholder", PLAINTEXT "plaintext", PRE "pre", PROGRESS "progress", Q "q", RB "rb",
    METER "meter", MULTIPLE "multiple", REL "rel", ROWS "rows", ROWSPAN "rowspan", RP "rp", RT "rt", RTC "rtc", RUBY "ruby", RULES "rules", S "s",
    SAMP "samp", SCRIPT "script", SEARCH "search", SECTION "section", SELECT "select", SELECTED "selected",
    SELECTEDCONTENT "selectedcontent", SHADOWROOTMODE "shadowrootmode", SIZE "size", SMALL "small", SOURCE "source", SPAN "span", SRC "src",
    SRCDOC "srcdoc", START "start", STRIKE "strike", STRONG "strong", STYLE "style", SUB "sub", SUMMARY "summary",
    SUP "sup", SVG "svg", TABLE "table", TBODY "tbody", TD "td", TEMPLATE "template", TEXT "text",
    TEXTAREA "textarea", TFOOT "tfoot", TH "th", THEAD "thead", TIME "time", TITLE "title", TR "tr", TRACK "track",
    TT "tt", TYPE "type", U "u", UL "ul", VALIGN "valign", VALUE "value", VAR "var", VIDEO "video", VLINK "vlink",
    VSPACE "vspace", WBR "wbr", WIDTH "width", WRAP "wrap", XMP "xmp", FOREIGN_OBJECT "foreignObject",
    REVERSED "reversed", SRCSET "srcset", SIZES "sizes", POSTER "poster", DATA "data", VIEW_BOX "viewBox",
}

/// All names of one tree. A page can invent as many as it likes, and they go when the tree goes.
pub struct Names {
    texts: Vec<String>,
    numbers: HashMap<String, Name>,
}

impl Names {
    pub fn new() -> Self {
        let mut names = Names { texts: Vec::new(), numbers: HashMap::new() };
        for text in KNOWN {
            names.add(text);
        }
        names
    }

    /// The name for this text, new if the tree has not seen it.
    pub fn add(&mut self, text: &str) -> Name {
        self.find(text).unwrap_or_else(|| {
            let name = Name(self.texts.len() as u32);
            self.texts.push(text.to_string());
            self.numbers.insert(text.to_string(), name);
            name
        })
    }

    /// None means that nothing in the tree has this name.
    pub fn find(&self, text: &str) -> Option<Name> {
        self.numbers.get(text).copied()
    }

    pub fn text(&self, name: Name) -> &str {
        &self.texts[name.0 as usize]
    }
}

impl Name {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}
