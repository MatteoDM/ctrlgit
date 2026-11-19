//! The little HTML a README writes around its images and titles — `<p align="center">`,
//! `<img src width>`, `<a href>`, `<h1>`, `<br>`, `<b>` — read into tags and text so the preview
//! can draw it as GitHub does. Anything past that (a table, a `<details>`, a script) is not read
//! here: the block is shown as the text it is, and nothing is ever run.

/// A piece of HTML: a tag that opens, one that closes, or the text between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    Text(&'a str),
    Open {
        /// Lowercase.
        name: String,
        /// Lowercase names, values as written (entities decoded).
        attrs: Vec<(String, String)>,
    },
    Close(String),
}

impl Token<'_> {
    pub fn attr(&self, name: &str) -> Option<&str> {
        match self {
            Token::Open { attrs, .. } => attrs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str()),
            _ => None,
        }
    }
}

/// The tags the preview draws. Any other makes the block show as its text.
pub fn is_known(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "center"
            | "span"
            | "a"
            | "img"
            | "br"
            | "hr"
            | "picture"
            | "source"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "b"
            | "strong"
            | "i"
            | "em"
            | "sub"
            | "sup"
            | "small"
            | "code"
            | "kbd"
            | "s"
            | "del"
            | "strike"
            | "u"
            | "ins"
    )
}

/// A tag that never has content, so never a closing tag either.
pub fn is_void(name: &str) -> bool {
    matches!(name, "img" | "br" | "hr" | "source")
}

/// Reads `html` into tags and text; comments are left out. `None` when it has a tag this
/// preview does not draw, a doctype, or a tag that never ends.
pub fn tokens(html: &str) -> Option<Vec<Token<'_>>> {
    let mut out = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            out.push(Token::Text(rest));
            break;
        };
        if at > 0 {
            out.push(Token::Text(&rest[..at]));
            rest = &rest[at..];
        }
        if let Some(after) = rest.strip_prefix("<!--") {
            let end = after.find("-->")?;
            rest = &after[end + 3..];
            continue;
        }
        match tag(rest) {
            Some((token, len)) => {
                match &token {
                    Token::Open { name, .. } | Token::Close(name) if !is_known(name) => {
                        return None;
                    }
                    _ => {}
                }
                out.push(token);
                rest = &rest[len..];
            }
            None if rest[1..]
                .starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') =>
            {
                return None;
            }
            // A `<` that starts no tag (`a < b`) is text.
            None => {
                out.push(Token::Text(&rest[..1]));
                rest = &rest[1..];
            }
        }
    }
    Some(out)
}

/// One tag at the start of `text`, `<` included, and its length.
pub fn tag(text: &str) -> Option<(Token<'static>, usize)> {
    let bytes = text.as_bytes();
    if bytes.first() != Some(&b'<') {
        return None;
    }
    let mut i = 1;
    let closing = bytes.get(i) == Some(&b'/');
    if closing {
        i += 1;
    }
    let name_start = i;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
        i += 1;
    }
    if i == name_start || !bytes[name_start].is_ascii_alphabetic() {
        return None;
    }
    let name = text[name_start..i].to_ascii_lowercase();
    let mut attrs = Vec::new();
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        match bytes.get(i)? {
            b'>' => {
                i += 1;
                break;
            }
            b'/' if bytes.get(i + 1) == Some(&b'>') => {
                i += 2;
                break;
            }
            _ if closing => return None,
            _ => {}
        }
        let key_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && !matches!(bytes[i], b'=' | b'>' | b'/' | b'"' | b'\'')
        {
            i += 1;
        }
        if i == key_start {
            return None;
        }
        let key = text[key_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if bytes.get(i) == Some(&b'=') {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            match bytes.get(i)? {
                quote @ (b'"' | b'\'') => {
                    let end = text[i + 1..].find(*quote as char)? + i + 1;
                    value = decode_entities(&text[i + 1..end]);
                    i = end + 1;
                }
                _ => {
                    let start = i;
                    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                        i += 1;
                    }
                    value = decode_entities(&text[start..i]);
                }
            }
        }
        attrs.push((key, value));
    }
    let token = if closing {
        Token::Close(name)
    } else {
        Token::Open { name, attrs }
    };
    Some((token, i))
}

/// `&amp;`, `&nbsp;`, `&#169;`, `&#xA9;` and the other common entities read as their characters.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest[1..]
            .find(';')
            .filter(|&end| end <= 10)
            .and_then(|end| {
                let name = &rest[1..1 + end];
                let c = match name {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some('\u{a0}'),
                    "copy" => Some('©'),
                    "reg" => Some('®'),
                    "trade" => Some('™'),
                    "mdash" => Some('—'),
                    "ndash" => Some('–'),
                    "hellip" => Some('…'),
                    "middot" => Some('·'),
                    "bull" => Some('•'),
                    _ => name
                        .strip_prefix("#x")
                        .or_else(|| name.strip_prefix("#X"))
                        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                        .or_else(|| name.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                        .and_then(char::from_u32),
                }?;
                Some((c, end + 2))
            });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(name: &str, attrs: &[(&str, &str)]) -> Token<'static> {
        Token::Open {
            name: name.to_string(),
            attrs: attrs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    #[test]
    fn a_readme_header_reads_into_tags_and_text() {
        let html = "<p align=\"center\">\n  <a href='https://x.org/?a=1&amp;b=2'><img src=logo.png width=200 alt=\"The logo\"/></a>\n  <!-- hidden -->\n  <br>\n</p>";
        assert_eq!(
            tokens(html).expect("read"),
            [
                open("p", &[("align", "center")]),
                Token::Text("\n  "),
                open("a", &[("href", "https://x.org/?a=1&b=2")]),
                open(
                    "img",
                    &[("src", "logo.png"), ("width", "200"), ("alt", "The logo")]
                ),
                Token::Close("a".into()),
                Token::Text("\n  "),
                Token::Text("\n  "),
                open("br", &[]),
                Token::Text("\n"),
                Token::Close("p".into()),
            ]
        );
    }

    #[test]
    fn a_tag_the_preview_does_not_draw_leaves_the_block_as_text() {
        assert_eq!(tokens("<details><summary>More</summary></details>"), None);
        assert_eq!(tokens("<table><tr><td>1</td></tr></table>"), None);
        assert_eq!(tokens("<script>alert(1)</script>"), None);
        assert_eq!(tokens("<!DOCTYPE html>"), None);
        assert_eq!(tokens("<img src=\"never ends"), None);
        assert_eq!(tokens("<!-- never ends"), None);
        assert_eq!(
            tokens("a < b").expect("text"),
            [Token::Text("a "), Token::Text("<"), Token::Text(" b")]
        );
    }

    #[test]
    fn entities_read_as_their_characters() {
        assert_eq!(
            decode_entities("a&nbsp;&amp;&#169;&#xA9;&copy; &bogus; & x"),
            "a\u{a0}&©©© &bogus; & x"
        );
    }
}
