//! Every property the program takes in: its type, its first value, how it is read and how Chromium prints it.
//! A value is read from its tokens when an element needs it, so there is one form of it and not a specified and a computed one.

use super::syntax::{Cursor, Token, write_ident, write_text};
use super::values::{Color, Context, Ink, Length, print_number, print_percent, print_px};
use std::fmt::Write;
use std::rc::Rc;

pub trait Print {
    fn print(&self, out: &mut String, style: &Computed);
}

/// Words that stand for themselves. More words after a = mean the same as the first.
macro_rules! keywords {
    ($($name:ident { $($word:ident $text:literal $(= $other:literal)*,)* })*) => { $(
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[allow(dead_code)] // Layout asks for the words that it treats apart from the others.
        pub enum $name { $($word,)* }
        impl $name {
            pub fn word(self) -> &'static str {
                match self { $($name::$word => $text,)* }
            }
            #[allow(dead_code)] // Some are read by a function that takes more than one word.
            pub fn read(c: &mut Cursor, _: &Context) -> Option<Self> {
                c.attempt(|c| {
                    let name = c.ident()?;
                    $(if name.eq_ignore_ascii_case($text) $(|| name.eq_ignore_ascii_case($other))* { return Some($name::$word); })*
                    None
                })
            }
        }
        impl Print for $name {
            fn print(&self, out: &mut String, _: &Computed) {
                out.push_str(self.word());
            }
        }
    )* };
}

keywords! {
    Display {
        Inline "inline", Block "block", FlowRoot "flow-root", InlineBlock "inline-block", None "none", Contents "contents",
        ListItem "list-item", InlineListItem "inline list-item", FlowRootListItem "flow-root list-item",
        InlineBlockListItem "inline flow-root list-item", Flex "flex" = "-webkit-flex", InlineFlex "inline-flex" = "-webkit-inline-flex",
        Grid "grid", InlineGrid "inline-grid", Table "table", InlineTable "inline-table", TableRowGroup "table-row-group",
        TableHeaderGroup "table-header-group", TableFooterGroup "table-footer-group", TableRow "table-row",
        TableCell "table-cell", TableColumn "table-column", TableColumnGroup "table-column-group", TableCaption "table-caption",
        Ruby "ruby", BlockRuby "block ruby", RubyText "ruby-text", Math "math", BlockMath "block math",
        WebkitBox "-webkit-box", WebkitInlineBox "-webkit-inline-box",
    }
    Position { Static "static", Relative "relative", Absolute "absolute", Fixed "fixed", Sticky "sticky", }
    Float { None "none", Left "left", Right "right", InlineStart "inline-start", InlineEnd "inline-end", }
    Clear { None "none", Left "left", Right "right", Both "both", InlineStart "inline-start", InlineEnd "inline-end", }
    BoxSizing { ContentBox "content-box", BorderBox "border-box", }
    Overflow { Visible "visible", Hidden "hidden", Clip "clip", Scroll "scroll", Auto "auto" = "overlay", }
    Visibility { Visible "visible", Hidden "hidden", Collapse "collapse", }
    TextAlign {
        Start "start" = "-webkit-auto", End "end", Left "left", Right "right", Center "center", Justify "justify",
        WebkitLeft "-webkit-left", WebkitRight "-webkit-right", WebkitCenter "-webkit-center", MatchParent "-webkit-match-parent",
        ThCenter "-internal-center",
    }
    TextAlignLast { Auto "auto", Start "start", End "end", Left "left", Right "right", Center "center", Justify "justify", }
    TextTransform { None "none", Capitalize "capitalize", Uppercase "uppercase", Lowercase "lowercase", MathAuto "math-auto", }
    WhiteSpaceCollapse { Collapse "collapse", Preserve "preserve", PreserveBreaks "preserve-breaks", BreakSpaces "break-spaces", }
    TextWrapMode { Wrap "wrap", Nowrap "nowrap", }
    TextWrapStyle { Auto "auto", Balance "balance", Pretty "pretty", Stable "stable", }
    WordBreak { Normal "normal", BreakAll "break-all", KeepAll "keep-all", BreakWord "break-word", AutoPhrase "auto-phrase", }
    OverflowWrap { Normal "normal", BreakWord "break-word", Anywhere "anywhere", }
    LineBreak { Auto "auto", Loose "loose", Normal "normal", Strict "strict", Anywhere "anywhere", AfterWhiteSpace "after-white-space", }
    Hyphens { Manual "manual", None "none", Auto "auto", }
    Direction { Ltr "ltr", Rtl "rtl", }
    WritingMode {
        HorizontalTb "horizontal-tb" = "lr" = "lr-tb" = "rl" = "rl-tb", VerticalRl "vertical-rl" = "tb" = "tb-rl",
        VerticalLr "vertical-lr" = "tb-lr", SidewaysRl "sideways-rl", SidewaysLr "sideways-lr",
    }
    TextOrientation { Mixed "mixed", Upright "upright", Sideways "sideways" = "sideways-right", }
    UnicodeBidi {
        Normal "normal", Embed "embed", Isolate "isolate" = "-webkit-isolate", BidiOverride "bidi-override",
        IsolateOverride "isolate-override" = "-webkit-isolate-override", Plaintext "plaintext" = "-webkit-plaintext",
    }
    ListStylePosition { Outside "outside", Inside "inside", }
    DecorationBreak { Slice "slice", Clone "clone", }
    BorderCollapse { Separate "separate", Collapse "collapse", }
    CaptionSide { Top "top", Bottom "bottom", }
    EmptyCells { Show "show", Hide "hide", }
    TableLayout { Auto "auto", Fixed "fixed", }
    Line {
        None "none", Hidden "hidden", Dotted "dotted", Dashed "dashed", Solid "solid", Double "double", Groove "groove", Ridge "ridge",
        Inset "inset", Outset "outset",
    }
    OutlineLine {
        None "none", Auto "auto", Dotted "dotted", Dashed "dashed", Solid "solid", Double "double", Groove "groove", Ridge "ridge",
        Inset "inset", Outset "outset",
    }
    FlexDirection { Row "row", RowReverse "row-reverse", Column "column", ColumnReverse "column-reverse", }
    FlexWrap { Nowrap "nowrap", Wrap "wrap", WrapReverse "wrap-reverse", }
    BoxOrient { Horizontal "horizontal" = "inline-axis", Vertical "vertical" = "block-axis", }
    ObjectFit { Fill "fill", Contain "contain", Cover "cover", None "none", ScaleDown "scale-down", }
    BackgroundBox { BorderBox "border-box", PaddingBox "padding-box", ContentBox "content-box", }
    BackgroundClip {
        BorderBox "border-box" = "border", PaddingBox "padding-box" = "padding", ContentBox "content-box" = "content", Text "text",
        BorderArea "border-area",
    }
    Attachment { Scroll "scroll", Fixed "fixed", Local "local", }
    Repeat { Repeat "repeat", NoRepeat "no-repeat", Space "space", Round "round", }
    BlendMode {
        Normal "normal", Multiply "multiply", Screen "screen", Overlay "overlay", Darken "darken", Lighten "lighten",
        ColorDodge "color-dodge", ColorBurn "color-burn", HardLight "hard-light", SoftLight "soft-light", Difference "difference",
        Exclusion "exclusion", Hue "hue", Saturation "saturation", Color "color", Luminosity "luminosity", PlusLighter "plus-lighter",
    }
    Isolation { Auto "auto", Isolate "isolate", }
    MaskComposite { Add "add" = "source-over", Subtract "subtract" = "source-out", Intersect "intersect" = "source-in", Exclude "exclude" = "xor", }
    TransformStyle { Flat "flat", Preserve3d "preserve-3d", }
    DecorationStyle { Solid "solid", Double "double", Dotted "dotted", Dashed "dashed", Wavy "wavy", }
    FontCaps {
        Normal "normal", SmallCaps "small-caps", AllSmallCaps "all-small-caps", PetiteCaps "petite-caps",
        AllPetiteCaps "all-petite-caps", Unicase "unicase", TitlingCaps "titling-caps",
    }
    FontKerning { Auto "auto", Normal "normal", None "none", }
    OpticalSizing { Auto "auto", None "none", }
    AlignWord {
        Normal "normal", Auto "auto", Stretch "stretch", Baseline "baseline", LastBaseline "last baseline", Start "start", End "end", Center "center",
        FlowStart "flow-start" = "flex-start", FlowEnd "flow-end" = "flex-end", SelfStart "self-start", SelfEnd "self-end", Left "left", Right "right",
        SpaceBetween "space-between", SpaceAround "space-around", SpaceEvenly "space-evenly",
    }
    TransformKind {
        Matrix "matrix", Matrix3d "matrix3d", Translate "translate", TranslateX "translateX", TranslateY "translateY",
        TranslateZ "translateZ", Translate3d "translate3d", Scale "scale", ScaleX "scaleX", ScaleY "scaleY", ScaleZ "scaleZ",
        Scale3d "scale3d", Rotate "rotate", RotateX "rotateX", RotateY "rotateY", RotateZ "rotateZ", Rotate3d "rotate3d", Skew "skew",
        SkewX "skewX", SkewY "skewY", Perspective "perspective",
    }
}

/// The table of all properties. Each group of values is held once and shared by all elements that did not change it.
macro_rules! properties {
    ($($kind:ident $Group:ident $group:ident {
        $($Prop:ident $field:ident: $type:ty = $first:expr, $name:literal, $read:expr;)*
    } $([$($more:ident: $more_type:ty = $more_first:expr;)*])?)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Prop { $($($Prop,)*)* }

        /// The name of each, and whether a child has the value of its parent.
        pub const LONGHANDS: &[(&str, Prop, bool)] = &[$($(($name, Prop::$Prop, properties!(@$kind)),)*)*];

        $(#[derive(Clone, Debug)] pub struct $Group { $(pub $field: $type,)* $($(pub $more: $more_type,)*)? })*

        /// The computed style of one element.
        #[derive(Clone, Debug)]
        pub struct Computed {
            $(pub $group: Rc<$Group>,)*
            /// The custom properties, with nothing left to fill in.
            pub custom: Rc<super::cascade::Custom>,
        }

        impl Computed {
            pub fn first() -> Computed {
                Computed { $($group: Rc::new($Group { $($field: $first,)* $($($more: $more_first,)*)? }),)* custom: Rc::default() }
            }

            /// What an element starts from: the inherited groups of its parent, and the first values of the others.
            pub fn child_of(parent: &Computed, first: &Computed) -> Computed {
                Computed { $($group: if properties!(@$kind) { parent.$group.clone() } else { first.$group.clone() },)* custom: parent.custom.clone() }
            }

            /// Reads a value, and sets it if there is a style to set it in. False if it is not valid.
            pub fn read(prop: Prop, c: &mut Cursor, context: &Context, into: Option<&mut Computed>) -> bool {
                match prop { $($(Prop::$Prop => {
                    let read: fn(&mut Cursor, &Context) -> Option<$type> = $read;
                    let value = read(c, context).filter(|_| c.is_done());
                    if let (Some(value), Some(style)) = (value.as_ref(), into) {
                        Rc::make_mut(&mut style.$group).$field = value.clone();
                    }
                    value.is_some()
                })*)* }
            }

            pub fn copy(&mut self, prop: Prop, from: &Computed) {
                match prop { $($(Prop::$Prop => Rc::make_mut(&mut self.$group).$field = from.$group.$field.clone(),)*)* }
            }

            pub fn print(&self, prop: Prop) -> String {
                let mut out = String::new();
                match prop {
                    Prop::FontSize => {
                        print_px(&mut out, self.font.drawn_size());
                        return out;
                    }
                    // The word means something only in a flex container or a grid.
                    Prop::MinWidth if self.layout.min_width == Size::Auto && !self.layout.is_item => return "0px".into(),
                    Prop::MinHeight if self.layout.min_height == Size::Auto && !self.layout.is_item => return "0px".into(),
                    _ => {}
                }
                match prop { $($(Prop::$Prop => Print::print(&self.$group.$field, &mut out, self),)*)* }
                out
            }
        }
    };
    (@inherited) => { true };
    (@own) => { false };
}

properties! {
    inherited Font font {
        FontFamily font_family: Rc<[Family]> = Rc::new([Family::Name("Times".into())]), "font-family", families;
        FontSize font_size: f32 = 16.0, "font-size", |c, x| font_size(c, x, false).map(|size| size.px);
        FontWeight font_weight: f32 = 400.0, "font-weight", font_weight;
        FontStyle font_style: FontStyle = FontStyle::Normal, "font-style", font_style;
        FontStretch font_stretch: Percentage = Percentage(100.0), "font-stretch", font_stretch;
        FontVariantCaps font_variant_caps: FontCaps = FontCaps::Normal, "font-variant-caps", FontCaps::read;
        FontVariantLigatures font_variant_ligatures: Words = Words::of("normal"), "font-variant-ligatures", |c, _| ligatures(c);
        FontVariantNumeric font_variant_numeric: Words = Words::of("normal"), "font-variant-numeric", |c, _| numeric(c);
        FontVariantEastAsian font_variant_east_asian: Words = Words::of("normal"), "font-variant-east-asian", |c, _| east_asian(c);
        FontVariantPosition font_variant_position: Words = Words::of("normal"), "font-variant-position", |c, _| words(c, &["sub super"], "normal");
        FontKerning font_kerning: FontKerning = FontKerning::Auto, "font-kerning", FontKerning::read;
        FontFeatureSettings font_feature_settings: Tags = Tags(Vec::new()), "font-feature-settings", |c, x| tags(c, x, false);
        FontVariationSettings font_variation_settings: Tags = Tags(Vec::new()), "font-variation-settings", |c, x| tags(c, x, true);
        FontOpticalSizing font_optical_sizing: OpticalSizing = OpticalSizing::Auto, "font-optical-sizing", OpticalSizing::read;
        LineHeight line_height: LineHeight = LineHeight::Normal, "line-height", line_height;
    } [
        // The size as a word from 0 for xx-small, and whether it came from a length. A monospace font makes the other sizes smaller.
        size_word: Option<usize> = Some(3);
        is_absolute: bool = false;
    ]
    // The order is the order in which values are read: what others depend on comes first.
    inherited Text text {
        Direction direction: Direction = Direction::Ltr, "direction", Direction::read;
        WritingMode writing_mode: WritingMode = WritingMode::HorizontalTb, "writing-mode", WritingMode::read;
        ColorScheme color_scheme: Scheme = Scheme::default(), "color-scheme", |c, _| scheme(c);
        Color color: Color = Color::BLACK, "color", |c, x| x.color(c);
        LetterSpacing letter_spacing: Spacing = Spacing(Length::ZERO, "normal"), "letter-spacing", |c, x| if c.keyword("normal") { Some(Spacing(Length::ZERO, "normal")) } else { x.length(c).map(|length| Spacing(length, "normal")) };
        WordSpacing word_spacing: Spacing = Spacing(Length::ZERO, "0px"), "word-spacing", |c, x| if c.keyword("normal") { Some(Spacing(Length::ZERO, "0px")) } else { x.length(c).map(|length| Spacing(length, "0px")) };
        TextAlign text_align: TextAlign = TextAlign::Start, "text-align", TextAlign::read;
        TextAlignLast text_align_last: TextAlignLast = TextAlignLast::Auto, "text-align-last", TextAlignLast::read;
        TextIndent text_indent: Indent = Indent { length: Length::ZERO, is_hanging: false, is_each_line: false }, "text-indent", indent;
        TextTransform text_transform: TextTransform = TextTransform::None, "text-transform", TextTransform::read;
        WhiteSpaceCollapse white_space_collapse: WhiteSpaceCollapse = WhiteSpaceCollapse::Collapse, "white-space-collapse", WhiteSpaceCollapse::read;
        TextWrapMode text_wrap_mode: TextWrapMode = TextWrapMode::Wrap, "text-wrap-mode", TextWrapMode::read;
        TextWrapStyle text_wrap_style: TextWrapStyle = TextWrapStyle::Auto, "text-wrap-style", TextWrapStyle::read;
        TabSize tab_size: TabSize = TabSize::Spaces(8.0), "tab-size", tab_size;
        WordBreak word_break: WordBreak = WordBreak::Normal, "word-break", WordBreak::read;
        OverflowWrap overflow_wrap: OverflowWrap = OverflowWrap::Normal, "overflow-wrap", OverflowWrap::read;
        LineBreak line_break: LineBreak = LineBreak::Auto, "line-break", LineBreak::read;
        Hyphens hyphens: Hyphens = Hyphens::Manual, "hyphens", Hyphens::read;
        TextOrientation text_orientation: TextOrientation = TextOrientation::Mixed, "text-orientation", TextOrientation::read;
        Visibility visibility: Visibility = Visibility::Visible, "visibility", Visibility::read;
        TextShadow text_shadow: Vec<Shadow> = Vec::new(), "text-shadow", |c, x| shadows(c, x, false);
        TextUnderlineOffset text_underline_offset: Auto<Length> = Auto::Auto, "text-underline-offset", |c, x| auto(c, x, length);
        TextUnderlinePosition text_underline_position: Words = Words::of("auto"), "text-underline-position", |c, _| words(c, &["from-font under", "left right"], "auto");
    }
    inherited List list {
        ListStyleType list_style_type: CounterStyle = CounterStyle::Name("disc".into()), "list-style-type", |c, _| counter_style(c, true);
        ListStylePosition list_style_position: ListStylePosition = ListStylePosition::Outside, "list-style-position", ListStylePosition::read;
        ListStyleImage list_style_image: Image = Image::None, "list-style-image", image_or_none;
        Quotes quotes: Quotes = Quotes::Auto, "quotes", |c, _| quotes(c);
        BorderCollapse border_collapse: BorderCollapse = BorderCollapse::Separate, "border-collapse", BorderCollapse::read;
        BorderSpacing border_spacing: Pair<Px> = Pair(Px(0.0), Px(0.0)), "border-spacing", |c, x| pair(c, x, |c, x| x.positive_px(c).map(Px));
        CaptionSide caption_side: CaptionSide = CaptionSide::Top, "caption-side", CaptionSide::read;
        EmptyCells empty_cells: EmptyCells = EmptyCells::Show, "empty-cells", EmptyCells::read;
    }
    own Layout layout {
        Display display: Display = Display::Inline, "display", display;
        Position position: Position = Position::Static, "position", Position::read;
        Float float: Float = Float::None, "float", Float::read;
        Clear clear: Clear = Clear::None, "clear", Clear::read;
        BoxSizing box_sizing: BoxSizing = BoxSizing::ContentBox, "box-sizing", BoxSizing::read;
        OverflowX overflow_x: Overflow = Overflow::Visible, "overflow-x", Overflow::read;
        OverflowY overflow_y: Overflow = Overflow::Visible, "overflow-y", Overflow::read;
        Width width: Size = Size::Auto, "width", |c, x| size(c, x, "auto");
        Height height: Size = Size::Auto, "height", |c, x| size(c, x, "auto");
        MinWidth min_width: Size = Size::Auto, "min-width", |c, x| size(c, x, "auto");
        MinHeight min_height: Size = Size::Auto, "min-height", |c, x| size(c, x, "auto");
        MaxWidth max_width: Size = Size::None, "max-width", |c, x| size(c, x, "none");
        MaxHeight max_height: Size = Size::None, "max-height", |c, x| size(c, x, "none");
        MarginTop margin_top: Auto<Length> = Auto::Is(Length::ZERO), "margin-top", |c, x| auto(c, x, length);
        MarginRight margin_right: Auto<Length> = Auto::Is(Length::ZERO), "margin-right", |c, x| auto(c, x, length);
        MarginBottom margin_bottom: Auto<Length> = Auto::Is(Length::ZERO), "margin-bottom", |c, x| auto(c, x, length);
        MarginLeft margin_left: Auto<Length> = Auto::Is(Length::ZERO), "margin-left", |c, x| auto(c, x, length);
        PaddingTop padding_top: Length = Length::ZERO, "padding-top", |c, x| x.positive_length(c);
        PaddingRight padding_right: Length = Length::ZERO, "padding-right", |c, x| x.positive_length(c);
        PaddingBottom padding_bottom: Length = Length::ZERO, "padding-bottom", |c, x| x.positive_length(c);
        PaddingLeft padding_left: Length = Length::ZERO, "padding-left", |c, x| x.positive_length(c);
        Top top: Auto<Length> = Auto::Auto, "top", |c, x| auto(c, x, length);
        Right right: Auto<Length> = Auto::Auto, "right", |c, x| auto(c, x, length);
        Bottom bottom: Auto<Length> = Auto::Auto, "bottom", |c, x| auto(c, x, length);
        Left left: Auto<Length> = Auto::Auto, "left", |c, x| auto(c, x, length);
        ZIndex z_index: Auto<i32> = Auto::Auto, "z-index", |c, x| auto(c, x, integer);
        VerticalAlign vertical_align: VerticalAlign = VerticalAlign::Baseline, "vertical-align", vertical_align;
        ContainerType container_type: Words = Words::of("normal"), "container-type", |c, _| words(c, &["inline-size size", "scroll-state"], "normal");
        ContainIntrinsicWidth contain_intrinsic_width: Option<Px> = None, "contain-intrinsic-width", contain_intrinsic;
        ContainIntrinsicHeight contain_intrinsic_height: Option<Px> = None, "contain-intrinsic-height", contain_intrinsic;
        OverflowClipMargin overflow_clip_margin: ClipMargin = ClipMargin(BackgroundBox::PaddingBox, 0.0), "overflow-clip-margin", clip_margin;
        AspectRatio aspect_ratio: AspectRatio = AspectRatio { has_auto: true, ratio: None }, "aspect-ratio", aspect_ratio;
        TableLayout table_layout: TableLayout = TableLayout::Auto, "table-layout", TableLayout::read;
        UnicodeBidi unicode_bidi: UnicodeBidi = UnicodeBidi::Normal, "unicode-bidi", UnicodeBidi::read;
    } [
        // The display before position, float or the parent made a block of it, which places a box that is absolute.
        own_display: Display = Display::Inline;
        // Its children are boxes of a flex container or a grid, each a block of its own.
        blockifies: bool = false;
        // It is such a child itself.
        is_item: bool = false;
        is_hidden: bool = false;
        // The top, right, bottom and left margins that come from the browser and not from the page. Filled in only without a doctype.
        usual_margins: [bool; 4] = [false; 4];
        outer_mode: WritingMode = WritingMode::HorizontalTb;
    ]
    own Border border {
        BorderTopWidth border_top_width: Px = Px(3.0), "border-top-width", line_width;
        BorderRightWidth border_right_width: Px = Px(3.0), "border-right-width", line_width;
        BorderBottomWidth border_bottom_width: Px = Px(3.0), "border-bottom-width", line_width;
        BorderLeftWidth border_left_width: Px = Px(3.0), "border-left-width", line_width;
        BorderTopStyle border_top_style: Line = Line::None, "border-top-style", Line::read;
        BorderRightStyle border_right_style: Line = Line::None, "border-right-style", Line::read;
        BorderBottomStyle border_bottom_style: Line = Line::None, "border-bottom-style", Line::read;
        BorderLeftStyle border_left_style: Line = Line::None, "border-left-style", Line::read;
        BorderTopColor border_top_color: Ink = Ink::Current, "border-top-color", |c, x| x.ink(c);
        BorderRightColor border_right_color: Ink = Ink::Current, "border-right-color", |c, x| x.ink(c);
        BorderBottomColor border_bottom_color: Ink = Ink::Current, "border-bottom-color", |c, x| x.ink(c);
        BorderLeftColor border_left_color: Ink = Ink::Current, "border-left-color", |c, x| x.ink(c);
        BorderTopLeftRadius border_top_left_radius: Pair<Length> = Pair(Length::ZERO, Length::ZERO), "border-top-left-radius", |c, x| pair(c, x, positive_length);
        BorderTopRightRadius border_top_right_radius: Pair<Length> = Pair(Length::ZERO, Length::ZERO), "border-top-right-radius", |c, x| pair(c, x, positive_length);
        BorderBottomRightRadius border_bottom_right_radius: Pair<Length> = Pair(Length::ZERO, Length::ZERO), "border-bottom-right-radius", |c, x| pair(c, x, positive_length);
        BorderBottomLeftRadius border_bottom_left_radius: Pair<Length> = Pair(Length::ZERO, Length::ZERO), "border-bottom-left-radius", |c, x| pair(c, x, positive_length);
        OutlineWidth outline_width: Px = Px(3.0), "outline-width", line_width;
        OutlineStyle outline_style: OutlineLine = OutlineLine::None, "outline-style", OutlineLine::read;
        OutlineColor outline_color: Ink = Ink::Current, "outline-color", |c, x| x.ink(c);
        OutlineOffset outline_offset: Px = Px(0.0), "outline-offset", |c, x| x.px(c).map(Px);
        BoxShadow box_shadow: Vec<Shadow> = Vec::new(), "box-shadow", |c, x| shadows(c, x, true);
    }
    own Paint paint {
        Opacity opacity: f32 = 1.0, "opacity", |c, x| x.number_or_percent(c).map(|value| value.clamp(0.0, 1.0) as f32);
        BackgroundColor background_color: Ink = Ink::Fixed(Color::TRANSPARENT), "background-color", |c, x| x.ink(c);
        BackgroundImage background_image: Vec<Image> = vec![Image::None], "background-image", |c, x| c.list(|c| image_or_none(c, x));
        BackgroundPositionX background_position_x: Vec<Length> = vec![Length::Percent(0.0)], "background-position-x", |c, x| c.list(|c| place(c, x, ["left", "right"]));
        BackgroundPositionY background_position_y: Vec<Length> = vec![Length::Percent(0.0)], "background-position-y", |c, x| c.list(|c| place(c, x, ["top", "bottom"]));
        BackgroundSize background_size: Vec<BackgroundSize> = vec![BackgroundSize::AUTO], "background-size", |c, x| c.list(|c| background_size(c, x));
        BackgroundRepeat background_repeat: Vec<(Repeat, Repeat)> = vec![(Repeat::Repeat, Repeat::Repeat)], "background-repeat", |c, x| c.list(|c| repeat(c, x));
        BackgroundAttachment background_attachment: Vec<Attachment> = vec![Attachment::Scroll], "background-attachment", |c, x| c.list(|c| Attachment::read(c, x));
        BackgroundOrigin background_origin: Vec<BackgroundBox> = vec![BackgroundBox::PaddingBox], "background-origin", |c, x| c.list(|c| BackgroundBox::read(c, x));
        BackgroundClip background_clip: Vec<BackgroundClip> = vec![BackgroundClip::BorderBox], "background-clip", |c, x| c.list(|c| BackgroundClip::read(c, x));
        Transform transform: Spaced<Transform> = Spaced(Vec::new()), "transform", transforms;
        TransformOrigin transform_origin: Point = Point(Length::Percent(50.0), Length::Percent(50.0), 0.0), "transform-origin", |c, x| origin(c, x);
        Translate translate: Option<Point> = None, "translate", translate;
        Rotate rotate: Option<Rotation> = None, "rotate", rotate;
        Scale scale: Option<[f32; 3]> = None, "scale", scale;
        Perspective perspective: Option<Px> = None, "perspective", |c, x| if c.keyword("none") { Some(None) } else { x.positive_px(c).map(|px| Some(Px(px))) };
        PerspectiveOrigin perspective_origin: Point = Point(Length::Percent(50.0), Length::Percent(50.0), 0.0), "perspective-origin", |c, x| position(c, x).map(|(x, y)| Point(x, y, 0.0));
        TransformStyle transform_style: TransformStyle = TransformStyle::Flat, "transform-style", TransformStyle::read;
        Filter filter: Option<Rc<str>> = None, "filter", filters;
        BackdropFilter backdrop_filter: Option<Rc<str>> = None, "backdrop-filter", filters;
        ClipPath clip_path: Option<Rc<str>> = None, "clip-path", |c, x| functions(c, x, "url inset circle ellipse polygon path rect xywh shape border-box padding-box content-box margin-box fill-box stroke-box view-box");
        MaskImage mask_image: Vec<Image> = vec![Image::None], "mask-image", |c, x| c.list(|c| image_or_none(c, x));
        MaskComposite mask_composite: Vec<MaskComposite> = vec![MaskComposite::Add], "mask-composite", |c, x| c.list(|c| MaskComposite::read(c, x));
        Clip clip: Auto<[Auto<Px>; 4]> = Auto::Auto, "clip", clip;
        MixBlendMode mix_blend_mode: BlendMode = BlendMode::Normal, "mix-blend-mode", BlendMode::read;
        Isolation isolation: Isolation = Isolation::Auto, "isolation", Isolation::read;
        WillChange will_change: Words = Words::of("auto"), "will-change", |c, _| will_change(c);
        Contain contain: Words = Words::of("none"), "contain", |c, _| if c.keyword("strict") { Some(Words::of("strict")) } else if c.keyword("content") { Some(Words::of("content")) } else { words(c, &["size inline-size", "layout", "style", "paint"], "none") };
    }
    own Flex flex {
        FlexDirection flex_direction: FlexDirection = FlexDirection::Row, "flex-direction", FlexDirection::read;
        FlexWrap flex_wrap: FlexWrap = FlexWrap::Nowrap, "flex-wrap", FlexWrap::read;
        FlexGrow flex_grow: f32 = 0.0, "flex-grow", |c, x| x.positive(c, |c| x.number(c).map(|value| value as f32));
        FlexShrink flex_shrink: f32 = 1.0, "flex-shrink", |c, x| x.positive(c, |c| x.number(c).map(|value| value as f32));
        FlexBasis flex_basis: Size = Size::Auto, "flex-basis", |c, x| if c.keyword("content") { Some(Size::Content) } else { size(c, x, "auto") };
        Order order: i32 = 0, "order", |c, x| x.integer(c);
        JustifyContent justify_content: Align = Align::NORMAL, "justify-content", |c, x| align(c, x, "normal stretch space-between space-around space-evenly", "center start end flow-start flow-end left right", false);
        JustifyItems justify_items: Align = Align::NORMAL, "justify-items", justify_items;
        JustifySelf justify_self: Align = Align { word: AlignWord::Auto, ..Align::NORMAL }, "justify-self", |c, x| align(c, x, "normal stretch auto", "center start end self-start self-end flow-start flow-end left right", true);
        AlignContent align_content: Align = Align::NORMAL, "align-content", align_content;
        AlignItems align_items: Align = Align::NORMAL, "align-items", |c, x| align(c, x, "normal stretch", "center start end self-start self-end flow-start flow-end", true);
        AlignSelf align_self: Align = Align { word: AlignWord::Auto, ..Align::NORMAL }, "align-self", |c, x| align(c, x, "normal stretch auto", "center start end self-start self-end flow-start flow-end", true);
        RowGap row_gap: Gap = Gap(None), "row-gap", gap;
        ColumnGap column_gap: Gap = Gap(None), "column-gap", gap;
        GridTemplateColumns grid_template_columns: Tracks = Tracks::default(), "grid-template-columns", tracks;
        GridTemplateRows grid_template_rows: Tracks = Tracks::default(), "grid-template-rows", tracks;
        GridTemplateAreas grid_template_areas: Areas = Areas(Vec::new()), "grid-template-areas", |c, _| areas(c);
        GridAutoColumns grid_auto_columns: Spaced<Track> = Spaced(vec![Track::AUTO]), "grid-auto-columns", auto_tracks;
        GridAutoRows grid_auto_rows: Spaced<Track> = Spaced(vec![Track::AUTO]), "grid-auto-rows", auto_tracks;
        GridAutoFlow grid_auto_flow: GridFlow = GridFlow { is_column: false, is_dense: false }, "grid-auto-flow", |c, _| grid_flow(c);
        GridRowStart grid_row_start: GridLine = GridLine::AUTO, "grid-row-start", grid_line;
        GridRowEnd grid_row_end: GridLine = GridLine::AUTO, "grid-row-end", grid_line;
        GridColumnStart grid_column_start: GridLine = GridLine::AUTO, "grid-column-start", grid_line;
        GridColumnEnd grid_column_end: GridLine = GridLine::AUTO, "grid-column-end", grid_line;
        ColumnCount column_count: Auto<i32> = Auto::Auto, "column-count", |c, x| auto(c, x, |c, x| x.integer(c).filter(|count| *count > 0));
        ColumnWidth column_width: Auto<Px> = Auto::Auto, "column-width", |c, x| auto(c, x, |c, x| x.positive_px(c).map(Px));
        BoxOrient box_orient: BoxOrient = BoxOrient::Horizontal, "-webkit-box-orient", BoxOrient::read;
        LineClamp line_clamp: Option<i32> = None, "-webkit-line-clamp", |c, x| if c.keyword("none") { Some(None) } else { x.integer(c).filter(|count| *count > 0).map(Some) };
    }
    own Extra extra {
        AnimationName animation_name: Words = Words::of("none"), "animation-name", |c, _| Some(animation_names(c));
        TextDecorationLine text_decoration_line: Words = Words::of("none"), "text-decoration-line", |c, _| decoration_line(c);
        TextDecorationStyle text_decoration_style: DecorationStyle = DecorationStyle::Solid, "text-decoration-style", DecorationStyle::read;
        TextDecorationColor text_decoration_color: Ink = Ink::Current, "text-decoration-color", |c, x| x.ink(c);
        TextDecorationThickness text_decoration_thickness: Thickness = Thickness::Auto, "text-decoration-thickness", thickness;
        TextOverflow text_overflow: TextOverflow = TextOverflow::Clip, "text-overflow", |c, _| text_overflow(c);
        Content content: Content = Content::Normal, "content", content;
        CounterReset counter_reset: Counters = Counters(Vec::new()), "counter-reset", |c, x| counters(c, x, 0);
        CounterIncrement counter_increment: Counters = Counters(Vec::new()), "counter-increment", |c, x| counters(c, x, 1);
        CounterSet counter_set: Counters = Counters(Vec::new()), "counter-set", |c, x| counters(c, x, 0);
        ObjectFit object_fit: ObjectFit = ObjectFit::Fill, "object-fit", ObjectFit::read;
        ObjectPosition object_position: Point = Point(Length::Percent(50.0), Length::Percent(50.0), 0.0), "object-position", |c, x| position(c, x).map(|(x, y)| Point(x, y, 0.0));
        BoxDecorationBreak box_decoration_break: DecorationBreak = DecorationBreak::Slice, "box-decoration-break", DecorationBreak::read;
        Appearance appearance: Words = Words::of("none"), "appearance", |c, _| words(c, &["auto button checkbox listbox menulist menulist-button meter progress-bar push-button radio searchfield slider-horizontal slider-vertical square-button textarea textfield base-select"], "none");
        ContentVisibility content_visibility: Words = Words::of("visible"), "content-visibility", |c, _| words(c, &["auto hidden"], "visible");
    }
}

// The types that are more than a word.

/// A list without commas. An empty one is none.
#[derive(Clone, Debug, PartialEq)]
pub struct Spaced<T>(pub Vec<T>);

/// A value, or the word auto.
#[derive(Clone, Debug, PartialEq)]
pub enum Auto<T> {
    Auto,
    Is(T),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// Also a name that was written with quotes.
    Name(Rc<str>),
    /// One of the words that mean a kind of font.
    Generic(Rc<str>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FontStyle {
    Normal,
    Italic,
    /// Degrees, None if none were written.
    Oblique(Option<f32>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Normal,
    Number(f32),
    Px(f32),
}

/// Words in the order in which they are printed.
#[derive(Clone, Debug, PartialEq)]
pub struct Words(pub Rc<str>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Percentage(pub f32);

/// A number that is printed with px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Px(pub f32);

/// Four letters and a number each.
#[derive(Clone, Debug, PartialEq)]
pub struct Tags(pub Vec<(Rc<str>, f32)>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scheme {
    pub words: Vec<Rc<str>>,
    pub is_only: bool,
}

/// A length, and how Chromium prints none.
#[derive(Clone, Debug, PartialEq)]
pub struct Spacing(pub Length, &'static str);

#[derive(Clone, Debug, PartialEq)]
pub struct Indent {
    pub length: Length,
    pub is_hanging: bool,
    pub is_each_line: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabSize {
    Spaces(f32),
    Px(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub ink: Ink,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub is_inset: bool,
    /// Only a box has a spread, and it is printed.
    is_box: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CounterStyle {
    None,
    Name(Rc<str>),
    Text(Rc<str>),
    /// What symbols() holds, as written.
    Symbols(Rc<str>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Quotes {
    Auto,
    None,
    Pairs(Vec<(Rc<str>, Rc<str>)>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair<T>(pub T, pub T);

#[derive(Clone, Debug, PartialEq)]
pub enum Size {
    Auto,
    /// Only for a maximum.
    None,
    Length(Length),
    MinContent,
    MaxContent,
    FitContent,
    Stretch,
    /// Only for flex-basis.
    Content,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VerticalAlign {
    Baseline,
    Sub,
    Super,
    TextTop,
    TextBottom,
    Middle,
    Top,
    Bottom,
    /// The middle of the box on the baseline, for align=middle on a picture.
    BaselineMiddle,
    Length(Length),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AspectRatio {
    pub has_auto: bool,
    pub ratio: Option<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Image {
    None,
    /// The whole address.
    Url(Rc<str>),
    Gradient(Rc<Gradient>),
    /// Several pictures with their resolution, and the type if one is written.
    Set(Vec<(Image, f32, Option<Rc<str>>)>),
    /// A kind that nothing draws yet, as Chromium prints it.
    Other(Rc<str>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub is_repeating: bool,
    pub shape: Shape,
    /// The colour space to mix in, such as "in oklch", or empty.
    pub space: Rc<str>,
    pub stops: Vec<Stop>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Degrees, where 0 points up.
    Angle(f32),
    /// Right and down are 1, left and up are -1.
    Corner(i8, i8),
    Radial {
        is_circle: bool,
        extent: Extent,
        at: Option<(Length, Length)>,
    },
    Conic {
        from: f32,
        at: Option<(Length, Length)>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Extent {
    ClosestSide,
    FarthestSide,
    ClosestCorner,
    FarthestCorner,
    Radii(Length, Option<Length>),
}

/// A colour and its place, or one of both. In a conic gradient Px is degrees.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub ink: Option<Ink>,
    pub at: Option<Length>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BackgroundSize {
    Cover,
    Contain,
    /// None is auto.
    Sizes(Option<Length>, Option<Length>),
}

impl BackgroundSize {
    const AUTO: BackgroundSize = BackgroundSize::Sizes(None, None);
}

/// How far what sticks out of a box with overflow: clip is still seen, and from which of its edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipMargin(pub BackgroundBox, pub f32);

/// Lengths are Px or percentages, and angles are Px too, in degrees. A plain number is Px as well.
#[derive(Clone, Debug, PartialEq)]
pub struct Transform {
    pub kind: TransformKind,
    pub args: Vec<Length>,
}

/// Two places that may hang on the size of the box, and the depth.
#[derive(Clone, Debug, PartialEq)]
pub struct Point(pub Length, pub Length, pub f32);

/// An axis and degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rotation(pub [f32; 3], pub f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Align {
    pub word: AlignWord,
    /// True for safe, false for unsafe.
    pub is_safe: Option<bool>,
    pub is_legacy: bool,
}

impl Align {
    pub const NORMAL: Align = Align { word: AlignWord::Normal, is_safe: None, is_legacy: false };
}

/// None is normal.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap(pub Option<Length>);

#[derive(Clone, Debug, PartialEq)]
pub enum Breadth {
    Auto,
    MinContent,
    MaxContent,
    Length(Length),
    Fr(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Track {
    Is(Breadth),
    MinMax(Breadth, Breadth),
    FitContent(Length),
}

impl Track {
    const AUTO: Track = Track::Is(Breadth::Auto);
}

#[derive(Clone, Debug, PartialEq)]
pub enum TrackItem {
    Names(Vec<Rc<str>>),
    Track(Track),
    Repeat(Times, Vec<TrackItem>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Times {
    Count(u32),
    Fill,
    Fit,
}

/// Empty and no subgrid is none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    pub is_subgrid: bool,
    pub items: Vec<TrackItem>,
}

/// Row by row the name of each cell, None for a dot.
#[derive(Clone, Debug, PartialEq)]
pub struct Areas(pub Vec<Vec<Option<Rc<str>>>>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridFlow {
    pub is_column: bool,
    pub is_dense: bool,
}

/// auto has neither number nor name.
#[derive(Clone, Debug, PartialEq)]
pub struct GridLine {
    pub is_span: bool,
    pub number: Option<i32>,
    pub name: Option<Rc<str>>,
}

impl GridLine {
    const AUTO: GridLine = GridLine { is_span: false, number: None, name: None };
}

#[derive(Clone, Debug, PartialEq)]
pub enum Thickness {
    Auto,
    FromFont,
    Length(Length),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TextOverflow {
    Clip,
    Ellipsis,
    Text(Rc<str>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Normal,
    None,
    /// The parts, and the words that stand for them where they cannot be seen.
    Parts(Vec<ContentPart>, Vec<ContentPart>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ContentPart {
    Text(Rc<str>),
    Image(Image),
    /// The name of the counter and, for counters(), what stands between two of them.
    Counter(Rc<str>, Option<Rc<str>>, CounterStyle),
    OpenQuote,
    CloseQuote,
    NoOpenQuote,
    NoCloseQuote,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Counters(pub Vec<(Rc<str>, i32)>);

// Reading.

type C<'a, 'b> = &'a mut Cursor<'b>;

fn length(c: C, x: &Context) -> Option<Length> {
    x.length(c)
}

fn positive_length(c: C, x: &Context) -> Option<Length> {
    x.positive_length(c)
}

fn integer(c: C, x: &Context) -> Option<i32> {
    x.integer(c)
}

fn auto<T>(c: C, x: &Context, read: impl Fn(C, &Context) -> Option<T>) -> Option<Auto<T>> {
    if c.keyword("auto") { Some(Auto::Auto) } else { read(c, x).map(Auto::Is) }
}

/// One value for both, or two.
fn pair<T: Clone>(c: C, x: &Context, read: impl Fn(C, &Context) -> Option<T>) -> Option<Pair<T>> {
    let first = read(c, x)?;
    let second = if c.is_done() { first.clone() } else { read(c, x)? };
    Some(Pair(first, second))
}

/// At most one word of each set, in any order, or the one word that means none of them.
fn words(c: C, sets: &[&str], none: &str) -> Option<Words> {
    if c.keyword(none) {
        return Some(Words(none.into()));
    }
    let mut found = vec![None; sets.len()];
    while let Some(name) = c.ident() {
        let has = |set: &&str| set.split(' ').any(|word| name.eq_ignore_ascii_case(word));
        let set = sets.iter().position(has)?;
        if found[set].replace(name.to_ascii_lowercase()).is_some() {
            return None;
        }
    }
    let found: Vec<String> = found.into_iter().flatten().collect();
    (!found.is_empty()).then(|| Words(found.join(" ").into()))
}

impl Words {
    pub fn of(text: &str) -> Words {
        Words(text.into())
    }

    pub fn has(&self, word: &str) -> bool {
        self.0.split(' ').any(|found| found == word)
    }
}

const GENERIC: &str = "serif sans-serif monospace cursive fantasy system-ui math emoji fangsong ui-serif ui-sans-serif ui-monospace ui-rounded";
const WIDE: &str = "inherit initial unset revert revert-layer default";

fn has_word(list: &str, name: &str) -> bool {
    list.split(' ').any(|word| name.eq_ignore_ascii_case(word))
}

fn families(c: C, _: &Context) -> Option<Rc<[Family]>> {
    c.list(|c| {
        if let Some(name) = c.text() {
            return Some(Family::Name(name.clone()));
        }
        let mut names = Vec::new();
        while let Some(name) = c.ident() {
            names.push(&**name);
        }
        match names[..] {
            [] => None,
            [name] if name.eq_ignore_ascii_case("BlinkMacSystemFont") => Some(Family::Name("system-ui".into())),
            [name] if has_word(GENERIC, name) => Some(Family::Generic(name.to_ascii_lowercase().into())),
            [name] if has_word(WIDE, name) => None,
            _ => Some(Family::Name(names.join(" ").into())),
        }
    })
    .map(Rc::from)
}

/// A font size, how it was written as a word, and whether it is free of the font around it.
pub struct NewSize {
    pub px: f32,
    pub word: Option<usize>,
    pub is_absolute: bool,
}

/// The sizes of the words xx-small to xxx-large, for a usual size of 16 and for one of 13.
pub fn word_size(word: usize, is_monospace: bool, is_quirky: bool) -> f32 {
    match (is_monospace, is_quirky) {
        (false, _) => [9.0, 10.0, 13.0, 16.0, 18.0, 24.0, 32.0, 48.0][word],
        (true, false) => [9.0, 10.0, 12.0, 13.0, 16.0, 20.0, 26.0, 39.0][word],
        (true, true) => [9.0, 9.0, 10.0, 13.0, 16.0, 20.0, 26.0, 40.0][word],
    }
}

/// Chromium makes no larger letters.
const LARGEST_FONT: f32 = 10_000.0;

pub fn font_size(c: C, x: &Context, is_monospace: bool) -> Option<NewSize> {
    const SIZES: [&str; 8] = ["xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large"];
    if let Some(word) = SIZES.iter().position(|size| c.keyword(size)) {
        return Some(NewSize { px: word_size(word, is_monospace, x.quirks), word: Some(word), is_absolute: false });
    }
    let of_parent = |factor: f64| {
        Some(NewSize { px: (x.font.font_size as f64 * factor) as f32, word: None, is_absolute: x.font.is_absolute })
    };
    if c.keyword("smaller") {
        return of_parent(1.0 / 1.2);
    }
    if c.keyword("larger") {
        return of_parent(1.2);
    }
    if c.keyword("math") {
        return of_parent(1.0);
    }
    let is_relative = match c.peek()? {
        Token::Dimension(_, unit) => has_word("em ex ch cap ic lh", unit),
        _ => false,
    };
    let length = x.positive_length(c)?;
    let is_relative = is_relative || matches!(length, Length::Percent(_));
    let px = match &length {
        Length::Px(px) => *px,
        Length::Percent(percent) => (x.font.font_size as f64 * *percent as f64 / 100.0) as f32,
        Length::Calc(_) => length.resolve(x.font.font_size),
    };
    Some(NewSize { px: px.min(LARGEST_FONT), word: None, is_absolute: x.font.is_absolute || !is_relative })
}

fn font_weight(c: C, x: &Context) -> Option<f32> {
    let parent = x.font.font_weight;
    if c.keyword("normal") {
        return Some(400.0);
    }
    if c.keyword("bold") {
        return Some(700.0);
    }
    if c.keyword("bolder") {
        return Some(if parent < 350.0 {
            400.0
        } else if parent < 550.0 {
            700.0
        } else {
            parent.max(900.0)
        });
    }
    if c.keyword("lighter") {
        return Some(if parent < 100.0 {
            parent
        } else if parent < 550.0 {
            100.0
        } else if parent < 750.0 {
            400.0
        } else {
            700.0
        });
    }
    let is_function = matches!(c.peek()?, Token::Function(_));
    let weight = x.number(c)?;
    (is_function || (1.0..=1000.0).contains(&weight)).then_some(weight.clamp(1.0, 1000.0) as f32)
}

fn font_style(c: C, x: &Context) -> Option<FontStyle> {
    if c.keyword("normal") {
        return Some(FontStyle::Normal);
    }
    if c.keyword("italic") {
        return Some(FontStyle::Italic);
    }
    c.keyword("oblique").then_some(())?;
    match x.angle(c, false) {
        Some(degrees) if !(-90.0..=90.0).contains(&degrees) => None,
        Some(0.0) => Some(FontStyle::Normal),
        degrees => Some(FontStyle::Oblique(degrees.map(|degrees| degrees as f32))),
    }
}

const STRETCHES: [(&str, f32); 9] = [
    ("ultra-condensed", 50.0),
    ("extra-condensed", 62.5),
    ("condensed", 75.0),
    ("semi-condensed", 87.5),
    ("normal", 100.0),
    ("semi-expanded", 112.5),
    ("expanded", 125.0),
    ("extra-expanded", 150.0),
    ("ultra-expanded", 200.0),
];

fn font_stretch(c: C, x: &Context) -> Option<Percentage> {
    let word = STRETCHES.iter().find(|(word, _)| c.keyword(word)).map(|(_, percent)| *percent);
    word.or_else(|| x.positive(c, |c| x.percent(c).map(|percent| percent as f32))).map(Percentage)
}

fn ligatures(c: C) -> Option<Words> {
    if c.keyword("none") {
        return Some(Words::of("none"));
    }
    let sets = [
        "common-ligatures no-common-ligatures",
        "discretionary-ligatures no-discretionary-ligatures",
        "historical-ligatures no-historical-ligatures",
        "contextual no-contextual",
    ];
    words(c, &sets, "normal")
}

fn numeric(c: C) -> Option<Words> {
    let sets = [
        "lining-nums oldstyle-nums",
        "proportional-nums tabular-nums",
        "diagonal-fractions stacked-fractions",
        "ordinal",
        "slashed-zero",
    ];
    words(c, &sets, "normal")
}

fn east_asian(c: C) -> Option<Words> {
    words(c, &["jis78 jis83 jis90 jis04 simplified traditional", "full-width proportional-width", "ruby"], "normal")
}

fn tags(c: C, x: &Context, is_axis: bool) -> Option<Tags> {
    if c.keyword("normal") {
        return Some(Tags(Vec::new()));
    }
    let mut tags = c.list(|c| {
        let tag = c.text().filter(|tag| tag.len() == 4 && tag.is_ascii())?;
        let number = if is_axis {
            x.number(c)?
        } else if c.keyword("on") || matches!(c.peek(), None | Some(Token::Comma)) {
            1.0
        } else if c.keyword("off") {
            0.0
        } else {
            x.integer(c).filter(|value| *value >= 0)? as f64
        };
        Some((tag.clone(), number as f32))
    })?;
    if is_axis {
        // The last value of an axis counts, and the axes stand in the order of their names.
        let mut last: Vec<(Rc<str>, f32)> = Vec::new();
        for tag in tags {
            last.retain(|(name, _)| *name != tag.0);
            last.push(tag);
        }
        last.sort_by(|a, b| a.0.cmp(&b.0));
        tags = last;
    }
    Some(Tags(tags))
}

fn line_height(c: C, x: &Context) -> Option<LineHeight> {
    if c.keyword("normal") {
        return Some(LineHeight::Normal);
    }
    if let Some(number) = c.attempt(|c| x.positive(c, |c| x.number(c).map(|value| value as f32))) {
        return Some(LineHeight::Number(number));
    }
    Some(LineHeight::Px(match x.positive_length(c)? {
        Length::Px(px) => px,
        Length::Percent(percent) => x.font.font_size * percent / 100.0,
        length => length.resolve(x.font.font_size),
    }))
}

fn scheme(c: C) -> Option<Scheme> {
    if c.keyword("normal") {
        return Some(Scheme::default());
    }
    let mut scheme = Scheme::default();
    while let Some(name) = c.ident() {
        if name.eq_ignore_ascii_case("only") {
            if std::mem::replace(&mut scheme.is_only, true) {
                return None;
            }
        } else if has_word("normal inherit initial unset revert revert-layer default", name) {
            return None;
        } else {
            scheme.words.push(if has_word("light dark", name) {
                name.to_ascii_lowercase().into()
            } else {
                name.clone()
            });
        }
    }
    (!scheme.words.is_empty()).then_some(scheme)
}

impl Scheme {
    /// Nobody prefers dark here, so it is dark only where a page allows nothing else.
    pub fn is_dark(&self) -> bool {
        let has = |name: &str| self.words.iter().any(|word| **word == *name);
        has("dark") && !has("light")
    }
}

fn indent(c: C, x: &Context) -> Option<Indent> {
    let mut indent = Indent { length: Length::ZERO, is_hanging: false, is_each_line: false };
    let mut has_length = false;
    while !c.is_done() {
        if !indent.is_hanging && c.keyword("hanging") {
            indent.is_hanging = true;
        } else if !indent.is_each_line && c.keyword("each-line") {
            indent.is_each_line = true;
        } else if !has_length {
            (indent.length, has_length) = (x.length(c)?, true);
        } else {
            return None;
        }
    }
    has_length.then_some(indent)
}

fn tab_size(c: C, x: &Context) -> Option<TabSize> {
    let number = c.attempt(|c| x.positive(c, |c| x.number(c).map(|value| value as f32)));
    number.map(TabSize::Spaces).or_else(|| x.positive_px(c).map(TabSize::Px))
}

fn shadows(c: C, x: &Context, is_box: bool) -> Option<Vec<Shadow>> {
    if c.keyword("none") {
        return Some(Vec::new());
    }
    c.list(|c| {
        let mut shadow = Shadow { ink: Ink::Current, x: 0.0, y: 0.0, blur: 0.0, spread: 0.0, is_inset: false, is_box };
        let (mut has_ink, mut has_lengths) = (false, false);
        while !matches!(c.peek(), None | Some(Token::Comma)) {
            if is_box && !shadow.is_inset && c.keyword("inset") {
                shadow.is_inset = true;
            } else if !has_ink && let Some(ink) = x.ink(c) {
                (shadow.ink, has_ink) = (ink, true);
            } else if !has_lengths {
                has_lengths = true;
                (shadow.x, shadow.y) = (x.px(c)?, x.px(c)?);
                if let Some(blur) = c.attempt(|c| x.px(c)) {
                    shadow.blur = Some(blur).filter(|blur| *blur >= 0.0)?;
                    shadow.spread = if is_box { c.attempt(|c| x.px(c)).unwrap_or(0.0) } else { 0.0 };
                }
            } else {
                return None;
            }
        }
        has_lengths.then_some(shadow)
    })
}

const COUNTER_STYLES: &str = "decimal decimal-leading-zero arabic-indic armenian upper-armenian lower-armenian bengali cambodian khmer cjk-decimal devanagari georgian gujarati gurmukhi hebrew kannada lao malayalam mongolian myanmar oriya persian lower-roman upper-roman tamil telugu thai tibetan lower-alpha lower-latin upper-alpha upper-latin lower-greek hiragana hiragana-iroha katakana katakana-iroha disc circle square disclosure-open disclosure-closed cjk-earthly-branch cjk-heavenly-stem japanese-informal japanese-formal korean-hangul-formal korean-hanja-informal korean-hanja-formal simp-chinese-informal simp-chinese-formal trad-chinese-informal trad-chinese-formal ethiopic-numeric";

fn counter_style(c: C, with_text: bool) -> Option<CounterStyle> {
    if c.keyword("none") {
        return Some(CounterStyle::None);
    }
    if with_text && let Some(text) = c.text() {
        return Some(CounterStyle::Text(text.clone()));
    }
    if let Some(mut inside) = c.function("symbols") {
        let kind =
            ["cyclic", "numeric", "alphabetic", "symbolic", "fixed"].into_iter().find(|kind| inside.keyword(kind));
        let mut out = kind.filter(|kind| *kind != "symbolic").map_or(String::new(), |kind| format!("{kind} "));
        while let Some(text) = inside.text() {
            let _ = write_text(&mut out, text);
            out.push(' ');
        }
        return (inside.is_done() && out.contains('"')).then(|| CounterStyle::Symbols(out.trim_end().into()));
    }
    let name = c.ident().filter(|name| !has_word(WIDE, name))?;
    Some(CounterStyle::Name(if has_word(COUNTER_STYLES, name) {
        name.to_ascii_lowercase().into()
    } else {
        name.clone()
    }))
}

fn quotes(c: C) -> Option<Quotes> {
    if c.keyword("auto") {
        return Some(Quotes::Auto);
    }
    if c.keyword("none") {
        return Some(Quotes::None);
    }
    let mut pairs = Vec::new();
    while let Some(open) = c.text() {
        pairs.push((open.clone(), c.text()?.clone()));
    }
    (!pairs.is_empty()).then_some(Quotes::Pairs(pairs))
}

fn display(c: C, x: &Context) -> Option<Display> {
    let whole = *c;
    if let Some(display) = Display::read(c, x)
        && c.is_done()
    {
        return Some(display);
    }
    // The long form: outside, inside and list-item in any order.
    *c = whole;
    let (mut is_inline, mut inside, mut is_item, mut count) = (None, None, false, 0);
    while let Some(name) = c.ident() {
        count += 1;
        match name.to_ascii_lowercase().as_str() {
            "block" if is_inline.is_none() => is_inline = Some(false),
            "inline" if is_inline.is_none() => is_inline = Some(true),
            "list-item" if !is_item => is_item = true,
            word @ ("flow" | "flow-root" | "flex" | "grid" | "table" | "ruby" | "math") if inside.is_none() => {
                inside = Some(word.to_string())
            }
            _ => return None,
        }
    }
    if count == 0 {
        return None;
    }
    let is_inline = is_inline.unwrap_or(matches!(inside.as_deref(), Some("ruby" | "math")));
    Some(match (inside.as_deref().unwrap_or("flow"), is_inline, is_item) {
        ("flow", false, false) => Display::Block,
        ("flow", true, false) => Display::Inline,
        ("flow", false, true) => Display::ListItem,
        ("flow", true, true) => Display::InlineListItem,
        ("flow-root", false, false) => Display::FlowRoot,
        ("flow-root", true, false) => Display::InlineBlock,
        ("flow-root", false, true) => Display::FlowRootListItem,
        ("flow-root", true, true) => Display::InlineBlockListItem,
        (_, _, true) => return None,
        ("flex", false, _) => Display::Flex,
        ("flex", ..) => Display::InlineFlex,
        ("grid", false, _) => Display::Grid,
        ("grid", ..) => Display::InlineGrid,
        ("table", false, _) => Display::Table,
        ("table", ..) => Display::InlineTable,
        ("ruby", false, _) => Display::BlockRuby,
        ("ruby", ..) => Display::Ruby,
        (_, false, _) => Display::BlockMath,
        _ => Display::Math,
    })
}

fn size(c: C, x: &Context, none: &str) -> Option<Size> {
    if c.keyword(none) {
        return Some(if none == "none" { Size::None } else { Size::Auto });
    }
    const WORDS: [(&str, Size); 7] = [
        ("min-content", Size::MinContent),
        ("max-content", Size::MaxContent),
        ("fit-content", Size::FitContent),
        ("-webkit-fit-content", Size::FitContent),
        ("stretch", Size::Stretch),
        ("-webkit-fill-available", Size::Stretch),
        ("-webkit-max-content", Size::MaxContent),
    ];
    let word = WORDS.into_iter().find(|(word, _)| c.keyword(word)).map(|(_, size)| size);
    word.or_else(|| x.positive_length(c).map(Size::Length))
}

fn vertical_align(c: C, x: &Context) -> Option<VerticalAlign> {
    let word = VERTICAL.iter().find(|(word, _)| c.keyword(word)).map(|(_, align)| align.clone());
    word.or_else(|| x.length(c).map(VerticalAlign::Length))
}

const VERTICAL: [(&str, VerticalAlign); 9] = [
    ("baseline", VerticalAlign::Baseline),
    ("sub", VerticalAlign::Sub),
    ("super", VerticalAlign::Super),
    ("text-top", VerticalAlign::TextTop),
    ("text-bottom", VerticalAlign::TextBottom),
    ("middle", VerticalAlign::Middle),
    ("top", VerticalAlign::Top),
    ("bottom", VerticalAlign::Bottom),
    ("-webkit-baseline-middle", VerticalAlign::BaselineMiddle),
];

fn aspect_ratio(c: C, x: &Context) -> Option<AspectRatio> {
    let mut has_auto = c.keyword("auto");
    let number = |c: C| x.positive(c, |c| x.number(c).map(|value| value as f32));
    let ratio = match c.attempt(number) {
        Some(width) => Some((width, if c.eat(&Token::Delim('/')) { number(c)? } else { 1.0 })),
        None => None,
    };
    has_auto |= !has_auto && ratio.is_some() && c.keyword("auto");
    (has_auto || ratio.is_some()).then_some(AspectRatio { has_auto, ratio })
}

/// Thin lines stay visible: whole pixels, and never less than one.
fn line_width(c: C, x: &Context) -> Option<Px> {
    let word = [("thin", 1.0), ("medium", 3.0), ("thick", 5.0)].into_iter().find(|(word, _)| c.keyword(word));
    let width = word.map(|(_, width)| width).or_else(|| x.positive_px(c))?;
    Some(Px(if width > 0.0 && width < 1.0 { 1.0 } else { width.floor() }))
}

fn image_or_none(c: C, x: &Context) -> Option<Image> {
    if c.keyword("none") { Some(Image::None) } else { image(c, x) }
}

fn image(c: C, x: &Context) -> Option<Image> {
    c.attempt(|c| match c.peek()? {
        Token::Url(url) => {
            c.next();
            Some(Image::Url(url.clone()))
        }
        Token::Function(name) => {
            let name = name.to_ascii_lowercase();
            let (_, mut inside) = c.block()?;
            let is_repeating = name.starts_with("repeating-");
            let image = match name.trim_start_matches("repeating-") {
                "linear-gradient" | "radial-gradient" | "conic-gradient" => {
                    let kind = name.trim_start_matches("repeating-").trim_end_matches("-gradient");
                    Image::Gradient(Rc::new(gradient(&mut inside, x, kind, is_repeating)?))
                }
                "image-set" | "-webkit-image-set" if !is_repeating => Image::Set(inside.list(|c| {
                    let image = c.text().map(|url| Image::Url(url.clone())).or_else(|| image(c, x))?;
                    let (mut resolution, mut kind) = (1.0, None);
                    while !matches!(c.peek(), None | Some(Token::Comma)) {
                        if let Some(mut inside) = c.function("type") {
                            kind = Some(inside.text()?.clone());
                        } else {
                            resolution = x.resolution(c)? as f32;
                        }
                    }
                    Some((image, resolution, kind))
                })?),
                "image"
                | "-webkit-linear-gradient"
                | "-webkit-radial-gradient"
                | "-webkit-repeating-linear-gradient"
                | "-webkit-repeating-radial-gradient"
                | "-webkit-gradient"
                | "-webkit-cross-fade" => {
                    let mut text = format!("{name}(");
                    computed_text(&mut inside, x, false, &mut text);
                    Image::Other(format!("{text})").into())
                }
                _ => return None,
            };
            inside.is_done().then_some(image)
        }
        _ => None,
    })
}

/// "in oklch longer hue", or nothing.
fn mix_space(c: C) -> Option<String> {
    let mut space = String::new();
    if c.keyword("in") {
        space = format!("in {}", c.ident()?.to_ascii_lowercase());
        for way in ["shorter", "longer", "increasing", "decreasing"] {
            if c.keyword(way) {
                c.keyword("hue").then_some(())?;
                space += &if way == "shorter" { String::new() } else { format!(" {way} hue") };
            }
        }
    }
    Some(space)
}

fn gradient(c: C, x: &Context, kind: &str, is_repeating: bool) -> Option<Gradient> {
    let before = *c;
    let mut space = mix_space(c)?;
    let shape = match kind {
        "linear" => {
            if c.keyword("to") {
                let (mut right, mut down) = (0, 0);
                while let Some(side) = c.ident() {
                    match side.to_ascii_lowercase().as_str() {
                        "left" if right == 0 => right = -1,
                        "right" if right == 0 => right = 1,
                        "top" if down == 0 => down = -1,
                        "bottom" if down == 0 => down = 1,
                        "in" if space.is_empty() => {
                            // The colour space may stand behind the direction, and this word was its first.
                            space = format!("in {}", c.ident()?.to_ascii_lowercase());
                        }
                        _ => return None,
                    }
                }
                if (right, down) == (0, 0) {
                    return None;
                }
                Shape::Corner(right, down)
            } else {
                x.angle(c, true).map_or(Shape::Corner(0, 1), |degrees| Shape::Angle(degrees as f32))
            }
        }
        "radial" => {
            let (mut is_circle, mut extent) = (None, None);
            loop {
                if is_circle.is_none() && c.keyword("circle") {
                    is_circle = Some(true);
                } else if is_circle.is_none() && c.keyword("ellipse") {
                    is_circle = Some(false);
                } else if extent.is_some() {
                    break;
                } else if c.keyword("closest-side") {
                    extent = Some(Extent::ClosestSide);
                } else if c.keyword("farthest-side") {
                    extent = Some(Extent::FarthestSide);
                } else if c.keyword("closest-corner") {
                    extent = Some(Extent::ClosestCorner);
                } else if c.keyword("farthest-corner") {
                    extent = Some(Extent::FarthestCorner);
                } else if let Some(first) = x.positive_length(c) {
                    extent = Some(Extent::Radii(first, x.positive_length(c)));
                } else {
                    break;
                }
            }
            let has_one_radius = matches!(extent, Some(Extent::Radii(_, None)));
            if is_circle
                .is_some_and(|is_circle| matches!(extent, Some(Extent::Radii(..))) && is_circle != has_one_radius)
            {
                return None;
            }
            let at = if c.keyword("at") { Some(position(c, x)?) } else { None };
            Shape::Radial {
                is_circle: is_circle.unwrap_or(has_one_radius),
                extent: extent.unwrap_or(Extent::FarthestCorner),
                at,
            }
        }
        _ => {
            let from = if c.keyword("from") { x.angle(c, true)? as f32 } else { 0.0 };
            let at = if c.keyword("at") { Some(position(c, x)?) } else { None };
            Shape::Conic { from, at }
        }
    };
    if space.is_empty() {
        space = mix_space(c)?;
    }
    if c.tokens.len() != before.tokens.len() {
        c.eat(&Token::Comma).then_some(())?;
    }
    let place = |c: C| if kind == "conic" { conic_place(c, x) } else { x.length(c) };
    let mut stops: Vec<Stop> = Vec::new();
    loop {
        let at = place(c);
        let ink = x.ink(c);
        let at = at.or_else(|| place(c));
        if ink.is_none() && (at.is_none() || stops.last().is_none_or(|stop| stop.ink.is_none())) {
            return None;
        }
        stops.push(Stop { ink, at });
        // A second place is the same colour once more.
        if ink.is_some()
            && let Some(second) = place(c)
        {
            stops.push(Stop { ink, at: Some(second) });
        }
        if !c.eat(&Token::Comma) {
            break;
        }
    }
    stops.last()?.ink?;
    Some(Gradient { is_repeating, shape, space: space.into(), stops })
}

fn conic_place(c: C, x: &Context) -> Option<Length> {
    let angle = x.angle(c, true).map(|degrees| Length::Px(degrees as f32));
    angle.or_else(|| x.percent(c).map(|percent| Length::Percent(percent as f32)))
}

/// One side of a background's place: a word, a length, or a length from a side.
fn place(c: C, x: &Context, [start, end]: [&str; 2]) -> Option<Length> {
    if c.keyword("center") {
        return Some(Length::Percent(50.0));
    }
    let side = if c.keyword(start) {
        Some(false)
    } else if c.keyword(end) {
        Some(true)
    } else {
        None
    };
    match (side, x.length(c)) {
        (None, length) => length,
        (Some(is_end), None) => Some(Length::Percent(if is_end { 100.0 } else { 0.0 })),
        (Some(false), length) => length,
        (Some(true), Some(length)) => Some(from_end(length, x)),
    }
}

/// 100% less this.
fn from_end(length: Length, x: &Context) -> Length {
    let mut text = String::new();
    length.print(&mut text);
    let sheet = super::syntax::Sheet::new(&format!("calc(100% - ({}))", text.trim_start_matches("calc")));
    x.length(&mut Cursor::new(&sheet.tokens)).unwrap_or(length)
}

/// A place in two directions, with one to four parts.
pub fn position(c: C, x: &Context) -> Option<(Length, Length)> {
    enum Part {
        X(Length),
        Y(Length),
        Any(Length),
    }
    let half = Length::Percent(50.0);
    let read = |c: C, with_offset: bool| {
        for (word, is_x, is_end) in
            [("left", true, false), ("right", true, true), ("top", false, false), ("bottom", false, true)]
        {
            if c.keyword(word) {
                let edge = Length::Percent(if is_end { 100.0 } else { 0.0 });
                let length = match if with_offset { x.length(c) } else { None } {
                    Some(offset) if is_end => from_end(offset, x),
                    offset => offset.unwrap_or(edge),
                };
                return Some(if is_x { Part::X(length) } else { Part::Y(length) });
            }
        }
        if c.keyword("center") { Some(Part::Any(Length::Percent(50.0))) } else { x.length(c).map(Part::Any) }
    };
    let join = |a: Part, b: Part| match (a, b) {
        (Part::X(a), Part::Y(b) | Part::Any(b)) | (Part::Any(a), Part::Y(b) | Part::Any(b)) => Some((a, b)),
        (Part::Y(b), Part::X(a) | Part::Any(a)) | (Part::Any(b), Part::X(a)) => Some((a, b)),
        _ => None,
    };
    // Four parts, each side with its offset. Three are only for backgrounds, and Chromium refuses them here.
    if let Some(four) = c.attempt(|c| {
        let offset = |c: C| {
            c.attempt(|c| {
                let mut word = *c;
                word.ident()?;
                x.length(&mut word)?;
                read(c, true).filter(|part| !matches!(part, Part::Any(_)))
            })
        };
        let a = offset(c)?;
        join(a, offset(c)?)
    }) {
        return Some(four);
    }
    let first = read(c, false)?;
    match c.attempt(|c| read(c, false)) {
        Some(second) => {
            // A length never stands before a side of the other direction: "5px left" means nothing.
            join(first, second)
        }
        None => Some(match first {
            Part::X(a) | Part::Any(a) => (a, half),
            Part::Y(b) => (half, b),
        }),
    }
}

fn background_size(c: C, x: &Context) -> Option<BackgroundSize> {
    if c.keyword("cover") {
        return Some(BackgroundSize::Cover);
    }
    if c.keyword("contain") {
        return Some(BackgroundSize::Contain);
    }
    let one = |c: C| if c.keyword("auto") { Some(None) } else { x.positive_length(c).map(Some) };
    let width = one(c)?;
    Some(BackgroundSize::Sizes(width, c.attempt(one).flatten()))
}

fn repeat(c: C, x: &Context) -> Option<(Repeat, Repeat)> {
    if c.keyword("repeat-x") {
        return Some((Repeat::Repeat, Repeat::NoRepeat));
    }
    if c.keyword("repeat-y") {
        return Some((Repeat::NoRepeat, Repeat::Repeat));
    }
    let first = Repeat::read(c, x)?;
    Some((first, Repeat::read(c, x).unwrap_or(first)))
}

fn transforms(c: C, x: &Context) -> Option<Spaced<Transform>> {
    if c.keyword("none") {
        return Some(Spaced(Vec::new()));
    }
    let mut out = Vec::new();
    while !c.is_done() {
        let (name, mut inside) = c.block()?;
        use TransformKind::*;
        let kinds = [
            Matrix,
            Matrix3d,
            Translate,
            TranslateX,
            TranslateY,
            TranslateZ,
            Translate3d,
            Scale,
            ScaleX,
            ScaleY,
            ScaleZ,
            Scale3d,
            Rotate,
            RotateX,
            RotateY,
            RotateZ,
            Rotate3d,
            Skew,
            SkewX,
            SkewY,
            Perspective,
        ];
        let kind = kinds.into_iter().find(|kind| kind.word().eq_ignore_ascii_case(name))?;
        let mut count = 0;
        let args = inside.list(|c| {
            count += 1;
            let number = |value: f64| Length::Px(value as f32);
            match kind {
                Matrix | Matrix3d => x.number(c).map(number),
                Scale | ScaleX | ScaleY | ScaleZ | Scale3d => x.number_or_percent(c).map(number),
                Rotate3d if count < 4 => x.number(c).map(number),
                Rotate | RotateX | RotateY | RotateZ | Rotate3d | Skew | SkewX | SkewY => x.angle(c, true).map(number),
                Perspective if c.keyword("none") => Some(number(f64::INFINITY)),
                Perspective => x.positive_px(c).map(Length::Px),
                TranslateZ => x.px(c).map(Length::Px),
                Translate3d if count == 3 => x.px(c).map(Length::Px),
                _ => x.length(c),
            }
        })?;
        let fits = match kind {
            Matrix => count == 6,
            Matrix3d => count == 16,
            Translate3d | Scale3d => count == 3,
            Rotate3d => count == 4,
            Translate | Scale | Skew => count <= 2,
            _ => count == 1,
        };
        if !fits || !inside.is_done() {
            return None;
        }
        out.push(Transform { kind, args });
    }
    (!out.is_empty()).then_some(Spaced(out))
}

fn origin(c: C, x: &Context) -> Option<Point> {
    let (a, b) = position(c, x)?;
    Some(Point(a, b, if c.is_done() { 0.0 } else { x.px(c)? }))
}

fn translate(c: C, x: &Context) -> Option<Option<Point>> {
    if c.keyword("none") {
        return Some(None);
    }
    let first = x.length(c)?;
    let second = if c.is_done() { Length::ZERO } else { x.length(c)? };
    Some(Some(Point(first, second, if c.is_done() { 0.0 } else { x.px(c)? })))
}

fn rotate(c: C, x: &Context) -> Option<Option<Rotation>> {
    if c.keyword("none") {
        return Some(None);
    }
    let axis = |c: C| {
        for (word, axis) in [("x", [1.0, 0.0, 0.0]), ("y", [0.0, 1.0, 0.0]), ("z", [0.0, 0.0, 1.0])] {
            if c.keyword(word) {
                return Some(axis);
            }
        }
        c.attempt(|c| Some([x.number(c)? as f32, x.number(c)? as f32, x.number(c)? as f32]))
    };
    let before = axis(c);
    let degrees = x.angle(c, false)? as f32;
    Some(Some(Rotation(before.or_else(|| axis(c)).unwrap_or([0.0, 0.0, 1.0]), degrees)))
}

fn scale(c: C, x: &Context) -> Option<Option<[f32; 3]>> {
    if c.keyword("none") {
        return Some(None);
    }
    let first = x.number_or_percent(c)? as f32;
    let second = if c.is_done() { first } else { x.number_or_percent(c)? as f32 };
    Some(Some([first, second, if c.is_done() { 1.0 } else { x.number_or_percent(c)? as f32 }]))
}

/// The size that stands for the content of a box whose content counts nothing. The word auto asks for the last size it had, and there is none.
fn contain_intrinsic(c: C, x: &Context) -> Option<Option<Px>> {
    c.keyword("auto");
    if c.keyword("none") { Some(None) } else { x.positive_px(c).map(|px| Some(Px(px))) }
}

fn clip_margin(c: C, x: &Context) -> Option<ClipMargin> {
    let from = BackgroundBox::read(c, x);
    let px = if from.is_some() && c.is_done() { 0.0 } else { x.positive_px(c)? };
    Some(ClipMargin(from.or_else(|| BackgroundBox::read(c, x)).unwrap_or(BackgroundBox::PaddingBox), px))
}

fn clip(c: C, x: &Context) -> Option<Auto<[Auto<Px>; 4]>> {
    if c.keyword("auto") {
        return Some(Auto::Auto);
    }
    let mut inside = c.function("rect")?;
    let mut sides = Vec::new();
    while !inside.is_done() {
        sides.push(auto(&mut inside, x, |c, x| x.px(c).map(Px))?);
        inside.eat(&Token::Comma);
    }
    sides.try_into().ok().map(Auto::Is)
}

/// The text of a value that no phase needs in parts, with its lengths in pixels and its colours as Chromium prints them.
fn computed_text(c: C, x: &Context, with_lengths: bool, out: &mut String) {
    while !c.tokens.is_empty() {
        if c.tokens[0] == Token::Space {
            c.space();
            if !out.ends_with(['(', ' ']) && !matches!(c.tokens.first(), None | Some(Token::Comma | Token::Close(_))) {
                out.push(' ');
            }
        } else if let Some(color) = x.color(c) {
            color.print(out);
        } else if c.attempt(|c| c.keyword("at").then_some(())).is_some() {
            if let Some((across, down)) = position(c, x) {
                out.push_str("at ");
                across.print(out);
                out.push(' ');
                down.print(out);
            }
        } else if matches!(c.tokens[0], Token::Number(number) if number.value == 0.0) && with_lengths {
            c.next();
            out.push_str("0px");
        } else if let Some(percent) = x.percent(c) {
            print_percent(out, percent as f32);
        } else if let Some(degrees) = x.angle(c, false) {
            print_number(out, degrees);
            out.push_str("deg");
        } else if let Some(number) = x.number(c) {
            print_number(out, number);
        } else if let Some(length) = x.length(c) {
            length.print(out);
        } else if let Some(token) = c.next() {
            let text = token.to_string();
            out.push_str(&if let Token::Ident(_) | Token::Function(_) = token {
                text.to_ascii_lowercase()
            } else {
                text
            });
            if *token == Token::Comma {
                out.push(' ');
            }
        }
    }
}

/// One picture effect after another, each with the values Chromium prints for it.
fn filters(c: C, x: &Context) -> Option<Option<Rc<str>>> {
    if c.keyword("none") {
        return Some(None);
    }
    let mut out = String::new();
    while !c.is_done() {
        out.push_str(if out.is_empty() { "" } else { " " });
        if let Some(Token::Url(url)) = c.peek() {
            c.next();
            let _ = write!(out, "url(").and_then(|()| write_text(&mut out, url)).and_then(|()| write!(out, ")"));
            continue;
        }
        let (name, mut inside) = c.block()?;
        let name = name.to_ascii_lowercase();
        let _ = write!(out, "{name}(");
        let is_empty = inside.is_done();
        match name.as_str() {
            "blur" => print_px(&mut out, if is_empty { 0.0 } else { x.positive_px(&mut inside)? }),
            "hue-rotate" => {
                print_number(&mut out, if is_empty { 0.0 } else { x.angle(&mut inside, true)? });
                out.push_str("deg");
            }
            "drop-shadow" => {
                let shadow = shadows(&mut inside, x, false)?.into_iter().next().filter(|_| !is_empty)?;
                shadow.ink.color(x.color).print(&mut out);
                for length in [shadow.x, shadow.y, shadow.blur] {
                    out.push(' ');
                    print_px(&mut out, length);
                }
            }
            "brightness" | "contrast" | "saturate" | "grayscale" | "invert" | "opacity" | "sepia" => {
                let share =
                    if is_empty { 1.0 } else { x.number_or_percent(&mut inside).filter(|share| *share >= 0.0)? };
                let has_end = matches!(name.as_str(), "grayscale" | "invert" | "opacity" | "sepia");
                print_number(&mut out, if has_end { share.min(1.0) } else { share });
            }
            _ => return None,
        }
        inside.is_done().then_some(())?;
        out.push(')');
    }
    (!out.is_empty()).then(|| Some(out.into()))
}

fn functions(c: C, x: &Context, names: &str) -> Option<Option<Rc<str>>> {
    if c.keyword("none") {
        return Some(None);
    }
    let mut check = *c;
    while let Some(part) = check.component() {
        let fits = match &part[0] {
            Token::Function(name) | Token::Ident(name) => has_word(names, name),
            Token::Url(_) => true,
            _ => false,
        };
        fits.then_some(())?;
    }
    (!c.is_done()).then_some(())?;
    let mut text = String::new();
    computed_text(c, x, true, &mut text);
    Some(Some(text.into()))
}

/// Every word that may name an animation. The other words of the short form are among them, "infinite" for one.
fn animation_names(c: C) -> Words {
    let mut names: Vec<&str> = Vec::new();
    while let Some(token) = c.next() {
        if let Token::Ident(name) | Token::Text(name) = token {
            names.push(name);
        }
    }
    Words::of(&names.join(" "))
}

fn will_change(c: C) -> Option<Words> {
    if c.keyword("auto") {
        return Some(Words::of("auto"));
    }
    let names = c.list(|c| {
        c.ident().filter(|name| {
            !has_word("inherit initial unset revert revert-layer default none all auto will-change", name)
        })
    })?;
    Some(Words(names.iter().map(|name| name.to_ascii_lowercase()).collect::<Vec<_>>().join(", ").into()))
}

fn align(c: C, x: &Context, plain: &str, places: &str, with_baseline: bool) -> Option<Align> {
    let word = |c: C, list: &str| c.attempt(|c| AlignWord::read(c, x).filter(|word| has_word(list, word.word())));
    if let Some(word) = word(c, plain) {
        return Some(Align { word, ..Align::NORMAL });
    }
    if with_baseline {
        let is_last = c.keyword("last");
        if is_last || c.keyword("first") {
            return c.keyword("baseline").then_some(Align {
                word: if is_last { AlignWord::LastBaseline } else { AlignWord::Baseline },
                ..Align::NORMAL
            });
        }
        if c.keyword("baseline") {
            return Some(Align { word: AlignWord::Baseline, ..Align::NORMAL });
        }
    }
    let is_safe = if c.keyword("safe") {
        Some(true)
    } else if c.keyword("unsafe") {
        Some(false)
    } else {
        None
    };
    Some(Align { word: word(c, places)?, is_safe, is_legacy: false })
}

fn align_content(c: C, x: &Context) -> Option<Align> {
    let align = align(
        c,
        x,
        "normal stretch space-between space-around space-evenly",
        "center start end flow-start flow-end",
        true,
    )?;
    (align.word != AlignWord::LastBaseline).then_some(align)
}

fn justify_items(c: C, x: &Context) -> Option<Align> {
    let is_first = c.keyword("legacy");
    if is_first && c.is_done() {
        return Some(Align::NORMAL);
    }
    let align =
        align(c, x, "normal stretch", "center start end self-start self-end flow-start flow-end left right", true)?;
    if is_first || c.keyword("legacy") {
        let fits =
            align.is_safe.is_none() && matches!(align.word, AlignWord::Left | AlignWord::Right | AlignWord::Center);
        return fits.then_some(Align { is_legacy: true, ..align });
    }
    Some(align)
}

fn gap(c: C, x: &Context) -> Option<Gap> {
    if c.keyword("normal") { Some(Gap(None)) } else { x.positive_length(c).map(|length| Gap(Some(length))) }
}

// Grids.

fn breadth(c: C, x: &Context, with_fr: bool) -> Option<Breadth> {
    for (word, breadth) in
        [("auto", Breadth::Auto), ("min-content", Breadth::MinContent), ("max-content", Breadth::MaxContent)]
    {
        if c.keyword(word) {
            return Some(breadth);
        }
    }
    if with_fr
        && let Some(Token::Dimension(number, unit)) = c.peek()
        && unit.eq_ignore_ascii_case("fr")
    {
        c.next();
        return (number.value >= 0.0).then_some(Breadth::Fr(number.value as f32));
    }
    x.positive_length(c).map(Breadth::Length)
}

fn track(c: C, x: &Context) -> Option<Track> {
    if let Some(mut inside) = c.function("minmax") {
        let min = breadth(&mut inside, x, false)?;
        inside.eat(&Token::Comma).then_some(())?;
        let max = breadth(&mut inside, x, true)?;
        return inside.is_done().then_some(Track::MinMax(min, max));
    }
    if let Some(mut inside) = c.function("fit-content") {
        let length = x.positive_length(&mut inside)?;
        return inside.is_done().then_some(Track::FitContent(length));
    }
    breadth(c, x, true).map(Track::Is)
}

fn is_line_name(name: &str) -> bool {
    !has_word(WIDE, name) && !has_word("span auto", name)
}

fn line_names(c: C) -> Option<Option<Vec<Rc<str>>>> {
    if c.peek() != Some(&Token::Open('[')) {
        return Some(None);
    }
    let (_, mut inside) = c.block()?;
    let mut names = Vec::new();
    while let Some(name) = inside.ident() {
        names.push(Some(name.clone()).filter(|name| is_line_name(name))?);
    }
    inside.is_done().then_some(Some(names))
}

/// Tracks and names until the end of the value or a slash.
fn track_list(c: C, x: &Context, is_subgrid: bool, may_repeat: bool) -> Option<Vec<TrackItem>> {
    let (mut items, mut autos) = (Vec::new(), 0);
    while !matches!(c.peek(), None | Some(Token::Delim('/'))) {
        if let Some(names) = line_names(c)? {
            // Two pairs of brackets need a track between them, but not in a subgrid.
            if !is_subgrid && matches!(items.last(), Some(TrackItem::Names(_))) {
                return None;
            }
            if !names.is_empty() || is_subgrid {
                items.push(TrackItem::Names(names));
            }
        } else if may_repeat && let Some(mut inside) = c.function("repeat") {
            let times = if inside.keyword("auto-fill") {
                Times::Fill
            } else if inside.keyword("auto-fit") && !is_subgrid {
                Times::Fit
            } else {
                Times::Count(x.integer(&mut inside).filter(|count| *count > 0)?.min(10_000) as u32)
            };
            inside.eat(&Token::Comma).then_some(())?;
            let inner = track_list(&mut inside, x, is_subgrid, false)?;
            let has_tracks = inner.iter().any(|item| matches!(item, TrackItem::Track(_)));
            autos += !matches!(times, Times::Count(_)) as u32;
            (inside.is_done() && has_tracks != is_subgrid).then_some(())?;
            items.push(TrackItem::Repeat(times, inner));
        } else {
            (!is_subgrid).then_some(())?;
            items.push(TrackItem::Track(track(c, x)?));
        }
    }
    // Beside a repeat that fills the space every track must have a length on one side.
    let is_fixed = |item: &TrackItem| match item {
        TrackItem::Track(
            Track::Is(Breadth::Length(_)) | Track::MinMax(Breadth::Length(_), _) | Track::MinMax(_, Breadth::Length(_)),
        ) => true,
        TrackItem::Names(_) => true,
        _ => false,
    };
    let all_fixed = items
        .iter()
        .all(|item| if let TrackItem::Repeat(_, inner) = item { inner.iter().all(is_fixed) } else { is_fixed(item) });
    (autos == 0 || (autos == 1 && (all_fixed || is_subgrid))).then_some(items)
}

fn tracks(c: C, x: &Context) -> Option<Tracks> {
    if c.keyword("none") {
        return Some(Tracks::default());
    }
    let is_subgrid = c.keyword("subgrid");
    let items = track_list(c, x, is_subgrid, true)?;
    let has_tracks = items.iter().any(|item| !matches!(item, TrackItem::Names(_)));
    (is_subgrid || has_tracks).then_some(Tracks { is_subgrid, items })
}

fn auto_tracks(c: C, x: &Context) -> Option<Spaced<Track>> {
    let mut out = vec![track(c, x)?];
    while !c.is_done() {
        out.push(track(c, x)?);
    }
    Some(Spaced(out))
}

fn area_row(text: &str) -> Option<Vec<Option<Rc<str>>>> {
    let (mut row, mut rest) = (Vec::new(), text.trim_start());
    while let Some(first) = rest.chars().next() {
        let is_dot = first == '.';
        let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii();
        let end = rest.find(|c| if is_dot { c != '.' } else { !is_name(c) }).unwrap_or(rest.len());
        (end > 0).then_some(())?;
        row.push((!is_dot).then(|| rest[..end].into()));
        rest = rest[end..].trim_start();
    }
    (!row.is_empty()).then_some(row)
}

/// Every name must fill one rectangle.
fn areas_fit(rows: &[Vec<Option<Rc<str>>>]) -> bool {
    let mut seen: Vec<(&str, [usize; 4], usize)> = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        if row.len() != rows[0].len() {
            return false;
        }
        for (x, name) in row.iter().enumerate() {
            let Some(name) = name else { continue };
            match seen.iter_mut().find(|(seen, ..)| *seen == &**name) {
                Some((_, [left, top, right, bottom], count)) => {
                    (*left, *top, *right, *bottom, *count) =
                        ((*left).min(x), (*top).min(y), (*right).max(x), (*bottom).max(y), *count + 1);
                }
                None => seen.push((name, [x, y, x, y], 1)),
            }
        }
    }
    seen.iter().all(|(_, [left, top, right, bottom], count)| (right - left + 1) * (bottom - top + 1) == *count)
}

fn areas(c: C) -> Option<Areas> {
    if c.keyword("none") {
        return Some(Areas(Vec::new()));
    }
    let mut rows = Vec::new();
    while let Some(text) = c.text() {
        rows.push(area_row(text)?);
    }
    (!rows.is_empty() && areas_fit(&rows)).then_some(Areas(rows))
}

fn grid_flow(c: C) -> Option<GridFlow> {
    let words = words(c, &["row column", "dense"], " ")?;
    Some(GridFlow { is_column: words.has("column"), is_dense: words.has("dense") })
}

fn grid_line(c: C, x: &Context) -> Option<GridLine> {
    if c.keyword("auto") {
        return Some(GridLine::AUTO);
    }
    let mut line = GridLine::AUTO;
    for i in 0..3 {
        if matches!(c.peek(), None | Some(Token::Delim('/'))) {
            break;
        }
        if !line.is_span && c.keyword("span") {
            // It never stands between the two others.
            line.is_span = true;
            (i != 1 || matches!(c.peek(), None | Some(Token::Delim('/')))).then_some(())?;
        } else if line.number.is_none()
            && let Some(number) = x.integer(c)
        {
            line.number = Some(number);
        } else {
            let name = c.ident().filter(|name| is_line_name(name) && line.name.is_none())?;
            line.name = Some(name.clone());
        }
    }
    let fits = match line.number {
        Some(number) => number != 0 && (!line.is_span || number > 0),
        None => line.name.is_some(),
    };
    fits.then_some(line)
}

// Text and generated content.

fn decoration_line(c: C) -> Option<Words> {
    for word in ["spelling-error", "grammar-error"] {
        if c.keyword(word) {
            return Some(Words(word.into()));
        }
    }
    words(c, &["underline", "overline", "line-through", "blink"], "none")
}

fn thickness(c: C, x: &Context) -> Option<Thickness> {
    if c.keyword("auto") {
        return Some(Thickness::Auto);
    }
    if c.keyword("from-font") { Some(Thickness::FromFont) } else { x.length(c).map(Thickness::Length) }
}

fn text_overflow(c: C) -> Option<TextOverflow> {
    if c.keyword("clip") {
        return Some(TextOverflow::Clip);
    }
    if c.keyword("ellipsis") {
        Some(TextOverflow::Ellipsis)
    } else {
        c.text().map(|text| TextOverflow::Text(text.clone()))
    }
}

fn content(c: C, x: &Context) -> Option<Content> {
    if c.keyword("normal") {
        return Some(Content::Normal);
    }
    if c.keyword("none") {
        return Some(Content::None);
    }
    let mut parts = Vec::new();
    while !matches!(c.peek(), None | Some(Token::Delim('/'))) {
        parts.push(content_part(c, x)?);
    }
    let mut words = Vec::new();
    if c.eat(&Token::Delim('/')) {
        words.push(content_part(c, x)?);
        while !c.is_done() {
            words.push(content_part(c, x)?);
        }
    }
    (!parts.is_empty()).then_some(Content::Parts(parts, words))
}

fn content_part(c: C, x: &Context) -> Option<ContentPart> {
    if let Some(text) = c.text() {
        return Some(ContentPart::Text(text.clone()));
    }
    for (word, part) in [
        ("open-quote", ContentPart::OpenQuote),
        ("close-quote", ContentPart::CloseQuote),
        ("no-open-quote", ContentPart::NoOpenQuote),
        ("no-close-quote", ContentPart::NoCloseQuote),
    ] {
        if c.keyword(word) {
            return Some(part);
        }
    }
    if let Some(mut inside) = c.function("attr") {
        let name = inside.ident()?;
        let other = if inside.eat(&Token::Comma) { inside.text()?.clone() } else { "".into() };
        x.is_own.set(true);
        return inside.is_done().then(|| ContentPart::Text((x.attrs)(name).map_or(other, Rc::from)));
    }
    let is_many = matches!(c.peek()?, Token::Function(name) if name.eq_ignore_ascii_case("counters"));
    if let Some(mut inside) = c.function(if is_many { "counters" } else { "counter" }) {
        let name = inside.ident()?.clone();
        let between =
            if is_many { inside.eat(&Token::Comma).then(|| inside.text().cloned()).flatten().map(Some)? } else { None };
        let style = if inside.eat(&Token::Comma) {
            counter_style(&mut inside, false)?
        } else {
            CounterStyle::Name("decimal".into())
        };
        return inside.is_done().then_some(ContentPart::Counter(name, between, style));
    }
    image(c, x).map(ContentPart::Image)
}

fn counters(c: C, x: &Context, usual: i32) -> Option<Counters> {
    if c.keyword("none") {
        return Some(Counters(Vec::new()));
    }
    let mut out = Vec::new();
    while let Some(name) = c.ident() {
        (!has_word(WIDE, name) && !name.eq_ignore_ascii_case("none")).then_some(())?;
        out.push((name.clone(), x.integer(c).unwrap_or(usual)));
    }
    (!out.is_empty()).then_some(Counters(out))
}

// Printing.

impl Print for f32 {
    fn print(&self, out: &mut String, _: &Computed) {
        print_number(out, *self as f64);
    }
}

impl Print for i32 {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(&self.to_string());
    }
}

impl Print for Px {
    fn print(&self, out: &mut String, _: &Computed) {
        print_px(out, self.0);
    }
}

impl Print for Percentage {
    fn print(&self, out: &mut String, _: &Computed) {
        print_percent(out, self.0);
    }
}

impl Print for Length {
    fn print(&self, out: &mut String, _: &Computed) {
        Length::print(self, out);
    }
}

impl Print for Color {
    fn print(&self, out: &mut String, _: &Computed) {
        Color::print(self, out);
    }
}

impl Print for Ink {
    fn print(&self, out: &mut String, style: &Computed) {
        self.color(style.text.color).print(out);
    }
}

impl Print for Words {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(&self.0);
    }
}

impl<T: Print> Print for Auto<T> {
    fn print(&self, out: &mut String, style: &Computed) {
        match self {
            Auto::Auto => out.push_str("auto"),
            Auto::Is(value) => value.print(out, style),
        }
    }
}

impl<T: Print> Print for Spaced<T> {
    fn print(&self, out: &mut String, style: &Computed) {
        out.push_str(if self.0.is_empty() { "none" } else { "" });
        for (i, item) in self.0.iter().enumerate() {
            out.push_str(if i > 0 { " " } else { "" });
            item.print(out, style);
        }
    }
}

impl<T: Print> Print for Vec<T> {
    fn print(&self, out: &mut String, style: &Computed) {
        if self.is_empty() {
            out.push_str("none");
        }
        for (i, item) in self.iter().enumerate() {
            out.push_str(if i > 0 { ", " } else { "" });
            item.print(out, style);
        }
    }
}

impl<T: Print> Print for Option<T> {
    fn print(&self, out: &mut String, style: &Computed) {
        match self {
            Some(value) => value.print(out, style),
            None => out.push_str("none"),
        }
    }
}

impl Print for Rc<str> {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(self);
    }
}

impl<T: Print + PartialEq> Print for Pair<T> {
    fn print(&self, out: &mut String, style: &Computed) {
        self.0.print(out, style);
        if self.0 != self.1 {
            out.push(' ');
            self.1.print(out, style);
        }
    }
}

impl Print for Rc<[Family]> {
    fn print(&self, out: &mut String, _: &Computed) {
        for (i, family) in self.iter().enumerate() {
            out.push_str(if i > 0 { ", " } else { "" });
            match family {
                Family::Generic(name) => out.push_str(name),
                Family::Name(name) => {
                    let starts_well = !name.starts_with(|c: char| c.is_ascii_digit())
                        && !name.starts_with("--")
                        && !name.is_empty()
                        && **name != *"-";
                    let is_ident = starts_well
                        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii());
                    let is_taken = has_word(GENERIC, name) || has_word(WIDE, name);
                    let _ = if is_ident && !is_taken { write_ident(out, name) } else { write_text(out, name) };
                }
            }
        }
    }
}

impl Print for FontStyle {
    fn print(&self, out: &mut String, _: &Computed) {
        match self {
            FontStyle::Normal => out.push_str("normal"),
            FontStyle::Italic => out.push_str("italic"),
            FontStyle::Oblique(None) => out.push_str("oblique"),
            FontStyle::Oblique(Some(degrees)) => {
                out.push_str("oblique ");
                print_number(out, *degrees as f64);
                out.push_str("deg");
            }
        }
    }
}

impl Print for Tags {
    fn print(&self, out: &mut String, _: &Computed) {
        if self.0.is_empty() {
            out.push_str("normal");
        }
        for (i, (tag, number)) in self.0.iter().enumerate() {
            out.push_str(if i > 0 { ", " } else { "" });
            let _ = write_text(out, tag);
            if *number != 1.0 {
                out.push(' ');
                print_number(out, *number as f64);
            }
        }
    }
}

impl Print for LineHeight {
    fn print(&self, out: &mut String, style: &Computed) {
        match self {
            LineHeight::Normal => out.push_str("normal"),
            LineHeight::Number(number) => print_px(out, number * style.font.drawn_size()),
            LineHeight::Px(px) => print_px(out, *px),
        }
    }
}

impl Print for Scheme {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(&if self.words.is_empty() { "normal".into() } else { self.words.join(" ") });
        out.push_str(if self.is_only { " only" } else { "" });
    }
}

impl Print for Spacing {
    fn print(&self, out: &mut String, _: &Computed) {
        if self.0 == Length::ZERO { out.push_str(self.1) } else { self.0.print(out) }
    }
}

impl Print for Indent {
    fn print(&self, out: &mut String, _: &Computed) {
        self.length.print(out);
        out.push_str(if self.is_hanging { " hanging" } else { "" });
        out.push_str(if self.is_each_line { " each-line" } else { "" });
    }
}

impl Print for TabSize {
    fn print(&self, out: &mut String, _: &Computed) {
        match self {
            TabSize::Spaces(count) => print_number(out, *count as f64),
            TabSize::Px(px) => print_px(out, *px),
        }
    }
}

impl Print for Shadow {
    fn print(&self, out: &mut String, style: &Computed) {
        self.ink.print(out, style);
        for length in [self.x, self.y, self.blur, self.spread].iter().take(if self.is_box { 4 } else { 3 }) {
            out.push(' ');
            print_px(out, *length);
        }
        out.push_str(if self.is_inset { " inset" } else { "" });
    }
}

impl Print for CounterStyle {
    fn print(&self, out: &mut String, _: &Computed) {
        let _ = match self {
            CounterStyle::None => std::fmt::Write::write_str(out, "none"),
            CounterStyle::Name(name) => write_ident(out, name),
            CounterStyle::Text(text) => write_text(out, text),
            CounterStyle::Symbols(symbols) => std::fmt::Write::write_fmt(out, format_args!("symbols({symbols})")),
        };
    }
}

impl Print for Quotes {
    fn print(&self, out: &mut String, _: &Computed) {
        match self {
            Quotes::Auto => out.push_str("auto"),
            Quotes::None => out.push_str("none"),
            Quotes::Pairs(pairs) => {
                for (i, text) in pairs.iter().flat_map(|(open, close)| [open, close]).enumerate() {
                    out.push_str(if i > 0 { " " } else { "" });
                    let _ = write_text(out, text);
                }
            }
        }
    }
}

impl Print for Size {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(match self {
            Size::Auto => "auto",
            Size::None => "none",
            Size::MinContent => "min-content",
            Size::MaxContent => "max-content",
            Size::FitContent => "fit-content",
            Size::Stretch => "stretch",
            Size::Content => "content",
            Size::Length(length) => return length.print(out),
        });
    }
}

impl Print for VerticalAlign {
    fn print(&self, out: &mut String, _: &Computed) {
        match self {
            VerticalAlign::Length(length) => length.print(out),
            word => out.push_str(VERTICAL.iter().find(|(_, align)| align == word).map_or("", |(name, _)| name)),
        }
    }
}

impl Print for AspectRatio {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(if self.has_auto { "auto" } else { "" });
        if let Some((width, height)) = self.ratio {
            out.push_str(if self.has_auto { " " } else { "" });
            print_number(out, width as f64);
            out.push_str(" / ");
            print_number(out, height as f64);
        }
    }
}

impl Print for Image {
    fn print(&self, out: &mut String, style: &Computed) {
        match self {
            Image::None => out.push_str("none"),
            Image::Url(url) => {
                out.push_str("url(");
                let _ = write_text(out, url);
                out.push(')');
            }
            Image::Other(text) => out.push_str(text),
            Image::Set(images) => {
                out.push_str("image-set(");
                for (i, (image, resolution, kind)) in images.iter().enumerate() {
                    out.push_str(if i > 0 { ", " } else { "" });
                    image.print(out, style);
                    out.push(' ');
                    print_number(out, *resolution as f64);
                    out.push_str("dppx");
                    if let Some(kind) = kind {
                        out.push_str(" type(");
                        let _ = write_text(out, kind);
                        out.push(')');
                    }
                }
                out.push(')');
            }
            Image::Gradient(gradient) => gradient.print(out, style),
        }
    }
}

impl Gradient {
    fn print(&self, out: &mut String, style: &Computed) {
        let mut parts = Vec::new();
        let place = |at: &Option<(Length, Length)>| {
            at.as_ref().map(|(x, y)| {
                let mut text = String::from("at ");
                x.print(&mut text);
                text.push(' ');
                y.print(&mut text);
                text
            })
        };
        let kind = match &self.shape {
            Shape::Angle(degrees) => {
                if *degrees != 180.0 {
                    let mut text = String::new();
                    print_number(&mut text, *degrees as f64);
                    parts.push(text + "deg");
                }
                "linear"
            }
            Shape::Corner(right, down) => {
                if (*right, *down) != (0, 1) {
                    let words =
                        ["to", ["left", "", "right"][(right + 1) as usize], ["top", "", "bottom"][(down + 1) as usize]];
                    parts.push(words.into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" "));
                }
                "linear"
            }
            Shape::Radial { is_circle, extent, at } => {
                parts.extend((*is_circle && !matches!(extent, Extent::Radii(..))).then(|| "circle".to_string()));
                match extent {
                    Extent::ClosestSide => parts.push("closest-side".into()),
                    Extent::FarthestSide => parts.push("farthest-side".into()),
                    Extent::ClosestCorner => parts.push("closest-corner".into()),
                    Extent::FarthestCorner => {}
                    Extent::Radii(first, second) => {
                        for length in [Some(first), second.as_ref()].into_iter().flatten() {
                            let mut text = String::new();
                            length.print(&mut text);
                            parts.push(text);
                        }
                    }
                }
                parts.extend(place(at));
                "radial"
            }
            Shape::Conic { from, at } => {
                if *from != 0.0 {
                    let mut text = String::from("from ");
                    print_number(&mut text, *from as f64);
                    parts.push(text + "deg");
                }
                parts.extend(place(at));
                "conic"
            }
        };
        parts.extend((!self.space.is_empty()).then(|| self.space.to_string()));
        out.push_str(if self.is_repeating { "repeating-" } else { "" });
        out.push_str(&format!("{kind}-gradient({}", parts.join(" ")));
        out.push_str(if parts.is_empty() { "" } else { ", " });
        for (i, stop) in self.stops.iter().enumerate() {
            out.push_str(if i > 0 { ", " } else { "" });
            if let Some(ink) = stop.ink {
                ink.print(out, style);
            }
            out.push_str(if stop.ink.is_some() && stop.at.is_some() { " " } else { "" });
            match &stop.at {
                Some(Length::Px(degrees)) if kind == "conic" => {
                    print_number(out, *degrees as f64);
                    out.push_str("deg");
                }
                Some(length) => length.print(out),
                None => {}
            }
        }
        out.push(')');
    }
}

impl Print for BackgroundSize {
    fn print(&self, out: &mut String, _: &Computed) {
        match self {
            BackgroundSize::Cover => out.push_str("cover"),
            BackgroundSize::Contain => out.push_str("contain"),
            BackgroundSize::Sizes(None, None) => out.push_str("auto"),
            BackgroundSize::Sizes(width, height) => {
                let print = |length: &Option<Length>, out: &mut String| match length {
                    Some(length) => length.print(out),
                    None => out.push_str("auto"),
                };
                print(width, out);
                out.push(' ');
                print(height, out);
            }
        }
    }
}

impl Print for (Repeat, Repeat) {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(&match self {
            (Repeat::Repeat, Repeat::NoRepeat) => "repeat-x".into(),
            (Repeat::NoRepeat, Repeat::Repeat) => "repeat-y".into(),
            (x, y) if x == y => x.word().to_string(),
            (x, y) => format!("{} {}", x.word(), y.word()),
        });
    }
}

impl Print for Transform {
    fn print(&self, out: &mut String, style: &Computed) {
        use TransformKind::*;
        // Chromium writes the short names as the long ones that say the same.
        let (zero, one) = (Length::ZERO, Length::Px(1.0));
        let arg = |i: usize| self.args[i].clone();
        let (kind, args) = match self.kind {
            TranslateX => (Translate, vec![arg(0), zero]),
            TranslateY => (Translate, vec![zero, arg(0)]),
            Translate if self.args.len() == 1 => (Translate, vec![arg(0), zero]),
            TranslateZ => (Translate3d, vec![zero.clone(), zero, arg(0)]),
            Scale if self.args.len() == 1 => (Scale, vec![arg(0), arg(0)]),
            ScaleX => (Scale, vec![arg(0), one]),
            ScaleY => (Scale, vec![one, arg(0)]),
            ScaleZ => (Scale3d, vec![one.clone(), one, arg(0)]),
            RotateX => (Rotate3d, vec![one, zero.clone(), zero, arg(0)]),
            RotateY => (Rotate3d, vec![zero.clone(), one, zero, arg(0)]),
            RotateZ => (Rotate3d, vec![zero.clone(), zero, one, arg(0)]),
            kind => (kind, self.args.clone()),
        };
        out.push_str(kind.word());
        out.push('(');
        for (i, arg) in args.iter().enumerate() {
            out.push_str(if i > 0 { ", " } else { "" });
            match (arg, kind) {
                (Length::Px(number), Rotate3d) if i < 3 => number.print(out, style),
                (Length::Px(number), Rotate | RotateX | RotateY | RotateZ | Rotate3d | Skew | SkewX | SkewY) => {
                    print_number(out, *number as f64);
                    out.push_str("deg");
                }
                (Length::Px(number), Perspective) if number.is_infinite() => out.push_str("none"),
                (Length::Px(number), Matrix | Matrix3d | Scale | ScaleX | ScaleY | ScaleZ | Scale3d) => {
                    number.print(out, style)
                }
                (arg, _) => arg.print(out),
            }
        }
        out.push(')');
    }
}

impl Print for Point {
    fn print(&self, out: &mut String, style: &Computed) {
        self.0.print(out);
        // translate leaves out what is nothing, and only it has a style where the whole may be missing.
        let is_translate = style.paint.translate.as_ref().is_some_and(|translate| std::ptr::eq(translate, self));
        if !is_translate || self.1 != Length::ZERO || self.2 != 0.0 {
            out.push(' ');
            self.1.print(out);
        }
        if self.2 != 0.0 {
            out.push(' ');
            print_px(out, self.2);
        }
    }
}

impl Print for ClipMargin {
    fn print(&self, out: &mut String, _: &Computed) {
        if self.0 != BackgroundBox::PaddingBox {
            out.push_str(self.0.word());
        }
        if self.0 == BackgroundBox::PaddingBox || self.1 != 0.0 {
            out.push_str(if out.is_empty() { "" } else { " " });
            print_px(out, self.1);
        }
    }
}

impl Print for Rotation {
    fn print(&self, out: &mut String, style: &Computed) {
        match self.0 {
            [0.0, 0.0, z] if z > 0.0 => {}
            [1.0, 0.0, 0.0] => out.push_str("x "),
            [0.0, 1.0, 0.0] => out.push_str("y "),
            axis => axis.iter().for_each(|part| {
                part.print(out, style);
                out.push(' ');
            }),
        }
        print_number(out, self.1 as f64);
        out.push_str("deg");
    }
}

impl Print for [f32; 3] {
    fn print(&self, out: &mut String, style: &Computed) {
        let count = if self[2] != 1.0 {
            3
        } else if self[1] != self[0] {
            2
        } else {
            1
        };
        for (i, part) in self[..count].iter().enumerate() {
            out.push_str(if i > 0 { " " } else { "" });
            part.print(out, style);
        }
    }
}

impl Print for [Auto<Px>; 4] {
    fn print(&self, out: &mut String, style: &Computed) {
        out.push_str("rect(");
        for (i, side) in self.iter().enumerate() {
            out.push_str(if i > 0 { ", " } else { "" });
            side.print(out, style);
        }
        out.push(')');
    }
}

impl Print for Align {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(if self.is_legacy { "legacy " } else { "" });
        out.push_str(self.is_safe.map_or("", |is_safe| if is_safe { "safe " } else { "unsafe " }));
        out.push_str(self.word.word());
    }
}

impl Print for Gap {
    fn print(&self, out: &mut String, _: &Computed) {
        match &self.0 {
            Some(length) => length.print(out),
            None => out.push_str("normal"),
        }
    }
}

impl Print for Breadth {
    fn print(&self, out: &mut String, _: &Computed) {
        match self {
            Breadth::Auto => out.push_str("auto"),
            Breadth::MinContent => out.push_str("min-content"),
            Breadth::MaxContent => out.push_str("max-content"),
            Breadth::Length(length) => length.print(out),
            Breadth::Fr(share) => {
                print_number(out, *share as f64);
                out.push_str("fr");
            }
        }
    }
}

impl Print for Track {
    fn print(&self, out: &mut String, style: &Computed) {
        match self {
            Track::Is(breadth) => breadth.print(out, style),
            Track::MinMax(min, max) => {
                out.push_str("minmax(");
                min.print(out, style);
                out.push_str(", ");
                max.print(out, style);
                out.push(')');
            }
            Track::FitContent(length) => {
                out.push_str("fit-content(");
                length.print(out);
                out.push(')');
            }
        }
    }
}

fn print_items(items: &[TrackItem], out: &mut String, style: &Computed) {
    for (i, item) in items.iter().enumerate() {
        out.push_str(if i > 0 { " " } else { "" });
        match item {
            TrackItem::Names(names) => {
                out.push('[');
                for (i, name) in names.iter().enumerate() {
                    out.push_str(if i > 0 { " " } else { "" });
                    let _ = write_ident(out, name);
                }
                out.push(']');
            }
            TrackItem::Track(track) => track.print(out, style),
            TrackItem::Repeat(times, items) => {
                out.push_str(&match times {
                    Times::Count(count) => format!("repeat({count}, "),
                    Times::Fill => "repeat(auto-fill, ".into(),
                    Times::Fit => "repeat(auto-fit, ".into(),
                });
                print_items(items, out, style);
                out.push(')');
            }
        }
    }
}

impl Print for Tracks {
    fn print(&self, out: &mut String, style: &Computed) {
        out.push_str(if self.is_subgrid {
            "subgrid"
        } else if self.items.is_empty() {
            "none"
        } else {
            ""
        });
        out.push_str(if self.is_subgrid && !self.items.is_empty() { " " } else { "" });
        print_items(&self.items, out, style);
    }
}

impl Print for Areas {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(if self.0.is_empty() { "none" } else { "" });
        for (i, row) in self.0.iter().enumerate() {
            let cells: Vec<&str> = row.iter().map(|name| name.as_deref().unwrap_or(".")).collect();
            out.push_str(if i > 0 { " " } else { "" });
            let _ = write_text(out, &cells.join(" "));
        }
    }
}

impl Print for GridFlow {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(match (self.is_column, self.is_dense) {
            (false, false) => "row",
            (false, true) => "dense",
            (true, false) => "column",
            (true, true) => "column dense",
        });
    }
}

impl Print for GridLine {
    fn print(&self, out: &mut String, _: &Computed) {
        let mut parts = Vec::new();
        parts.extend(self.is_span.then(|| "span".to_string()));
        parts.extend(
            self.number
                .filter(|number| !(self.is_span && *number == 1 && self.name.is_some()))
                .map(|number| number.to_string()),
        );
        parts.extend(self.name.as_ref().map(|name| Token::Ident(name.clone()).to_string()));
        out.push_str(&if parts.is_empty() { "auto".into() } else { parts.join(" ") });
    }
}

impl Print for Thickness {
    fn print(&self, out: &mut String, _: &Computed) {
        match self {
            Thickness::Auto => out.push_str("auto"),
            Thickness::FromFont => out.push_str("from-font"),
            Thickness::Length(length) => length.print(out),
        }
    }
}

impl Print for TextOverflow {
    fn print(&self, out: &mut String, _: &Computed) {
        match self {
            TextOverflow::Clip => out.push_str("clip"),
            TextOverflow::Ellipsis => out.push_str("ellipsis"),
            TextOverflow::Text(text) => {
                let _ = write_text(out, text);
            }
        }
    }
}

impl Print for ContentPart {
    fn print(&self, out: &mut String, style: &Computed) {
        match self {
            ContentPart::Text(text) => {
                let _ = write_text(out, text);
            }
            ContentPart::Image(image) => image.print(out, style),
            ContentPart::Counter(name, between, counter) => {
                out.push_str(if between.is_some() { "counters(" } else { "counter(" });
                let _ = write_ident(out, name);
                if let Some(between) = between {
                    out.push_str(", ");
                    let _ = write_text(out, between);
                }
                if *counter != CounterStyle::Name("decimal".into()) {
                    out.push_str(", ");
                    counter.print(out, style);
                }
                out.push(')');
            }
            ContentPart::OpenQuote => out.push_str("open-quote"),
            ContentPart::CloseQuote => out.push_str("close-quote"),
            ContentPart::NoOpenQuote => out.push_str("no-open-quote"),
            ContentPart::NoCloseQuote => out.push_str("no-close-quote"),
        }
    }
}

impl Print for Content {
    fn print(&self, out: &mut String, style: &Computed) {
        // On an element, and only those are asked for, none is the same as normal.
        let Content::Parts(parts, words) = self else { return out.push_str("normal") };
        for (i, part) in parts.iter().enumerate() {
            out.push_str(if i > 0 { " " } else { "" });
            part.print(out, style);
        }
        for (i, part) in words.iter().enumerate() {
            out.push_str(if i > 0 { " " } else { " / " });
            part.print(out, style);
        }
    }
}

impl Print for Counters {
    fn print(&self, out: &mut String, _: &Computed) {
        out.push_str(if self.0.is_empty() { "none" } else { "" });
        for (i, (name, value)) in self.0.iter().enumerate() {
            out.push_str(if i > 0 { " " } else { "" });
            let _ = write_ident(out, name);
            out.push_str(&format!(" {value}"));
        }
    }
}
