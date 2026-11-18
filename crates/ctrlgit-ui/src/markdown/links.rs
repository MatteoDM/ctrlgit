//! Where a link of a Markdown document leads, decided before anything opens: a heading of the
//! same document, a file of the repository (at the revision being read), a web page or an email
//! for the browser, or nowhere, with the reason. Pure functions: tested without a window.

/// What a click on a link does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// A heading of the document on screen: the anchor, without the `#`.
    Anchor(String),
    /// A file or folder of the repository, relative to its root, and the heading in it.
    File {
        path: String,
        anchor: Option<String>,
    },
    /// An `http`, `https` or `mailto` address, for the browser.
    Web(String),
    /// Not opened, and why.
    Refused(String),
}

/// The schemes the browser is asked to open. Any other (`file:`, `javascript:`, `ms-msdt:`,
/// `vscode:`…) could start a program or read a local file: it is refused.
const WEB_SCHEMES: [&str; 3] = ["http", "https", "mailto"];

/// Where `url`, written in the document at `doc_path` (relative to the repository's root),
/// leads.
pub fn classify(url: &str, doc_path: &str) -> LinkTarget {
    let url = url.trim();
    if url.is_empty() {
        return LinkTarget::Refused("The link has no address".to_string());
    }
    if url.chars().any(|c| c.is_control()) {
        return LinkTarget::Refused("The link's address has control characters".to_string());
    }
    if let Some(anchor) = url.strip_prefix('#') {
        return LinkTarget::Anchor(anchor.to_string());
    }
    if let Some(scheme) = scheme(url) {
        let lower = scheme.to_ascii_lowercase();
        if WEB_SCHEMES.contains(&lower.as_str()) {
            return LinkTarget::Web(url.to_string());
        }
        return LinkTarget::Refused(format!(
            "{lower}: links are not opened: only http, https and mailto links open, in the browser"
        ));
    }
    if url.starts_with("//") || url.starts_with("\\\\") {
        return LinkTarget::Refused(
            "Links to another host without a scheme (//host/…) are not opened".to_string(),
        );
    }
    let (rest, anchor) = match url.split_once('#') {
        Some((rest, anchor)) => (rest, Some(anchor.to_string())),
        None => (url, None),
    };
    let rest = rest.split_once('?').map_or(rest, |(path, _)| path);
    let decoded = percent_decode(rest).replace('\\', "/");
    if decoded.chars().any(|c| c.is_control()) {
        return LinkTarget::Refused("The link's address has control characters".to_string());
    }
    if decoded.is_empty() {
        // `?x` or `#x` alone: this document.
        return match anchor {
            Some(anchor) => LinkTarget::Anchor(anchor),
            None => LinkTarget::File {
                path: doc_path.to_string(),
                anchor: None,
            },
        };
    }
    let base = if decoded.starts_with('/') {
        // GitHub reads a leading `/` as the repository's root.
        ""
    } else {
        doc_path.rsplit_once('/').map_or("", |(dir, _)| dir)
    };
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return LinkTarget::Refused(format!("{url} points outside the repository"));
                }
            }
            // `/C:/…`, `%43:/…`, `C%3A/…`: on Windows a drive replaces the repository's folder
            // when the path is joined to it (`Path::join`); `name:stream` is a file's hidden
            // stream. Neither is a file of the repository.
            part if part.contains(':') => {
                return LinkTarget::Refused(format!("{url} points outside the repository"));
            }
            part => parts.push(part),
        }
    }
    LinkTarget::File {
        path: parts.join("/"),
        anchor,
    }
}

/// The scheme of an absolute address (`https` of `https://…`), if it has one. A Windows path
/// (`C:\…`, `C:/…`) counts as one: a letter scheme, refused like `file:`.
fn scheme(url: &str) -> Option<&str> {
    let (scheme, _) = url.split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    (first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
    .then_some(scheme)
}

/// `%20` and the like decoded; a `%` that doesn't start an escape, or bytes that aren't UTF-8,
/// are kept as written.
pub fn percent_decode(text: &str) -> String {
    if !text.contains('%') {
        return text.to_string();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(high * 16 + low);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Whether a path names a Markdown file, which opens in the preview.
pub fn is_markdown_path(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "md" | "markdown" | "mdown" | "mkd" | "mkdn" | "mdwn"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, anchor: Option<&str>) -> LinkTarget {
        LinkTarget::File {
            path: path.to_string(),
            anchor: anchor.map(str::to_string),
        }
    }

    /// Review 2026-11-18, M7: a drive written after a `/` or with `%` escapes is not a scheme,
    /// and on Windows `Path::join` with it replaces the repository's folder.
    #[test]
    fn a_drive_or_a_stream_is_never_a_file_of_the_repository() {
        for url in [
            "/C:/Windows/win.ini",
            "%43:/Users/Public/secret.png",
            "C%3A/Users/Public/secret.png",
            "/c:/x.md",
            "docs/../D:/x.md",
            "notes.md:hidden",
            "a%00b.md",
        ] {
            assert!(
                matches!(classify(url, "README.md"), LinkTarget::Refused(_)),
                "{url} -> {:?}",
                classify(url, "README.md")
            );
        }
    }

    #[test]
    fn relative_links_resolve_against_the_documents_folder() {
        assert_eq!(classify("docs/X.md", "README.md"), file("docs/X.md", None));
        assert_eq!(
            classify("../README.md#section", "docs/USER_GUIDE.md"),
            file("README.md", Some("section"))
        );
        assert_eq!(
            classify("./a/./b.md", "docs/x.md"),
            file("docs/a/b.md", None)
        );
        assert_eq!(
            classify("/src/main.rs", "docs/deep/x.md"),
            file("src/main.rs", None)
        );
        assert_eq!(
            classify("my%20file.md?plain=1#L3", "x.md"),
            file("my file.md", Some("L3"))
        );
        assert_eq!(
            classify("assets\\logo.png", "README.md"),
            file("assets/logo.png", None)
        );
        assert_eq!(classify("docs/", "README.md"), file("docs", None));
        assert_eq!(
            classify("#usage", "README.md"),
            LinkTarget::Anchor("usage".to_string())
        );
        assert_eq!(
            classify("?x#usage", "README.md"),
            LinkTarget::Anchor("usage".to_string())
        );
        assert!(
            matches!(classify("../../etc/passwd", "docs/x.md"), LinkTarget::Refused(reason) if reason.contains("outside the repository"))
        );
    }

    #[test]
    fn only_web_and_mail_addresses_go_to_the_browser() {
        for url in [
            "https://example.com/a?b#c",
            "http://x",
            "HTTPS://X",
            "mailto:me@example.com",
        ] {
            assert_eq!(
                classify(url, "README.md"),
                LinkTarget::Web(url.to_string()),
                "{url}"
            );
        }
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ms-msdt:/id PCWDiagnostic",
            "vscode://file/x",
            "C:\\Windows\\system32\\calc.exe",
            "data:text/html,hi",
            "//evil.example.com/x",
            "https://example.com/\u{7}",
            "",
        ] {
            assert!(
                matches!(classify(url, "README.md"), LinkTarget::Refused(_)),
                "{url} is refused"
            );
        }
        let LinkTarget::Refused(reason) = classify("ms-msdt:/id", "README.md") else {
            unreachable!()
        };
        assert_eq!(
            reason,
            "ms-msdt: links are not opened: only http, https and mailto links open, in the browser"
        );
    }

    #[test]
    fn escapes_are_decoded_and_bad_ones_kept() {
        assert_eq!(percent_decode("a%20b%2Fc"), "a b/c");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
        assert_eq!(percent_decode("%C3%A9"), "é");
        assert_eq!(percent_decode("%FF"), "%FF");
    }

    #[test]
    fn markdown_files_are_known_by_their_extension() {
        assert!(is_markdown_path("README.md"));
        assert!(is_markdown_path("docs/Guide.MARKDOWN"));
        assert!(!is_markdown_path("md"));
        assert!(!is_markdown_path("notes.txt"));
    }
}
