# Phase 3 learnings

- 2026-12-24: In calc() a sign needs white space on both sides. A parser that looks for * or / first and eats the space loses "a + b". This one mistake broke most of the values on wikipedia and half of the media queries.
- 2026-12-24: Chromium answers many values from the layout and not from the style. The checks hide the root element before they read, which gives the plain computed style. display, min-width and min-height change when the root is hidden, so those are read before.
- 2026-12-24: b and strong are "bolder", so bold inside bold is 900. The text of the standard says so, and it is easy to write 700.
- 2026-12-24: flex-start prints as flow-start and flex-end as flow-end in Chromium 159. transform is a matrix in getComputedStyle, so the checks read it through computedStyleMap(), which writes translateX(5px) as translate(5px, 0px).
- 2026-12-24: The font size has more rules than any other property. A family that becomes monospace alone scales the size by 13/16, unless a length was given. A keyword has its own table instead, and other tables without a doctype. A size that no length set is never drawn below 6 pixels, but an em inside still counts from the smaller size.
- 2026-12-24: Chromium measures ex, ch and cap at the font size cut to whole hundredths of a pixel, and ex is the drawn height of the letter x and not what the font file says. The digits of the system font differ from Core Text by about 3%. That is open and matters when text is measured.
- 2026-12-24: The profile matrices to the white of D50 give Chromium's mixed colours to the sixth digit. The matrices of CSS Color 4 give only four digits. a98-rgb agrees only to three digits either way.
- 2026-12-24: revert-layer in an important declaration passes over every layer above its own, the style attribute included. The standard reads as if those should still count. We follow Chromium.
- 2026-12-24: An inline element that runs in another direction than the box around it becomes an inline-block. display: contents is not such a box, so its parent counts.
- 2026-12-24: Without a doctype a table takes the colour of the body, not of its parent, and starts with the usual font again.
- 2026-12-24: A font without a bold or slanted face gives a null reference from Core Text. Rust's then_some builds its value first, so the null was released and the program died. then() with a closure is right there.
- 2026-12-24: The text command must keep words that are not displayed, because the opening checks compare all words of the tree. The style only decides where a line ends.
- 2026-12-25: 700 random pages leave 9 with a difference, all but one in the sixth digit after a chain of font sizes. That is the order of rounding inside Chromium. 600 damaged sheets and 9 hard ones, such as 60 variables that double each other, end with an answer.
