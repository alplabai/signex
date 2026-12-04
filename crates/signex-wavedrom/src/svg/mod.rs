//! A small SVG element tree and its writer. Output is deterministic: one
//! element per line, attributes in insertion order, numbers rounded to three
//! decimals and never written with an exponent.

use crate::theme::Color;

/// An SVG element.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Element {
    tag: &'static str,
    attributes: Vec<(&'static str, String)>,
    children: Vec<Child>,
    /// Children written with no line breaks between them, as text with
    /// `xml:space="preserve"` needs: a break there would draw as a space.
    inline: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Child {
    Element(Element),
    Text(String),
}

impl Element {
    pub fn new(tag: &'static str) -> Element {
        Element {
            tag,
            attributes: Vec::new(),
            children: Vec::new(),
            inline: false,
        }
    }

    /// Writes the children with no line breaks (text with `<tspan>`s).
    pub fn inline(mut self) -> Element {
        self.inline = true;
        self
    }

    /// Sets an attribute (text value).
    pub fn attr(mut self, name: &'static str, value: impl Into<String>) -> Element {
        self.attributes.push((name, value.into()));
        self
    }

    /// Sets an attribute to a number.
    pub fn num(self, name: &'static str, value: f64) -> Element {
        self.attr(name, number(value))
    }

    /// Sets `fill` or `stroke` to `colour`, with its opacity when it is not
    /// opaque.
    pub fn paint(self, attribute: &'static str, colour: Color) -> Element {
        let element = self.attr(attribute, colour.hex());
        match colour.opacity() {
            Some(opacity) if attribute == "fill" => element.num("fill-opacity", opacity),
            Some(opacity) => element.num("stroke-opacity", opacity),
            None => element,
        }
    }

    pub fn child(mut self, child: Element) -> Element {
        self.children.push(Child::Element(child));
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Element>) -> Element {
        self.children
            .extend(children.into_iter().map(Child::Element));
        self
    }

    pub fn text(mut self, text: impl Into<String>) -> Element {
        self.children.push(Child::Text(text.into()));
        self
    }

    pub fn push(&mut self, child: Element) {
        self.children.push(Child::Element(child));
    }

    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }

    /// The element as SVG text.
    pub fn write(&self) -> String {
        let mut out = String::new();
        self.write_into(&mut out, false);
        out
    }

    /// `in_line`: inside an inline parent, so no line break after the
    /// element either.
    fn write_into(&self, out: &mut String, in_line: bool) {
        let end = if in_line { "" } else { "\n" };
        out.push('<');
        out.push_str(self.tag);
        for (name, value) in &self.attributes {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            escape_into(value, true, out);
            out.push('"');
        }
        if self.children.is_empty() {
            out.push_str("/>");
            out.push_str(end);
            return;
        }
        out.push('>');
        let inline = in_line || self.inline;
        let has_elements = self
            .children
            .iter()
            .any(|child| matches!(child, Child::Element(_)));
        if has_elements && !inline {
            out.push('\n');
        }
        for child in &self.children {
            match child {
                Child::Element(element) => element.write_into(out, inline),
                Child::Text(text) => escape_into(text, false, out),
            }
        }
        out.push_str("</");
        out.push_str(self.tag);
        out.push('>');
        out.push_str(end);
    }
}

/// A number as SVG text: rounded to three decimals, no exponent, no `-0`.
pub(crate) fn number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let thousandths = value * 1000.0;
    if !thousandths.is_finite() {
        // Too large to need rounding (and never "inf").
        return format!("{}", value.round());
    }
    let rounded = thousandths.round() / 1000.0;
    if rounded == 0.0 {
        return "0".to_string();
    }
    format!("{rounded}")
}

/// XML-escapes `text` into `out`, dropping characters XML cannot hold.
fn escape_into(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\t' | '\n' | '\r' if attribute => {
                out.push_str(&format!("&#{};", u32::from(c)));
            }
            '\t' | '\n' | '\r' => out.push(c),
            c if is_xml_char(c) => out.push(c),
            _ => {}
        }
    }
}

fn is_xml_char(c: char) -> bool {
    c >= '\u{20}' && c != '\u{FFFE}' && c != '\u{FFFF}'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_nested_elements_with_escaped_text() {
        let svg = Element::new("g")
            .attr("id", "a\"b")
            .child(Element::new("text").num("x", 1.5).text("x < y & \u{1}z"))
            .write();
        assert_eq!(
            svg,
            "<g id=\"a&quot;b\">\n<text x=\"1.5\">x &lt; y &amp; z</text>\n</g>\n"
        );
    }

    #[test]
    fn inline_children_have_no_line_breaks() {
        let svg = Element::new("g")
            .child(
                Element::new("text")
                    .inline()
                    .text("a")
                    .child(Element::new("tspan").text("<b>"))
                    .text("c"),
            )
            .write();
        assert_eq!(svg, "<g>\n<text>a<tspan>&lt;b&gt;</tspan>c</text>\n</g>\n");
    }

    #[test]
    fn numbers_have_no_exponent_and_no_negative_zero() {
        assert_eq!(number(-0.0001), "0");
        assert_eq!(number(1234567.0), "1234567");
        assert_eq!(number(1e-7), "0");
        assert_eq!(number(0.1 + 0.2), "0.3");
        assert_eq!(number(f64::NAN), "0");
        assert_eq!(number(-2.5), "-2.5");
        assert!(!number(1e306).contains("inf"));
    }
}
