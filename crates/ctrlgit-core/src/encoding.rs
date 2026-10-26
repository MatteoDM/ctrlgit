//! Reading text in other encodings than UTF-8: the encodings the diff and file views offer, and
//! guessing which one a file was written in.

use encoding_rs::Encoding;

/// The choice that asks for the encoding to be guessed from the bytes.
pub const GUESS: &str = "guess";

/// The name of UTF-8, the encoding text is read in unless the user picks another.
pub const UTF8: &str = "UTF-8";

/// An encoding the views offer: its `encoding_rs` name and what the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextEncoding {
    pub name: &'static str,
    pub label: &'static str,
}

const fn enc(name: &'static str, label: &'static str) -> TextEncoding {
    TextEncoding { name, label }
}

/// The encodings most files are written in, UTF-8 first, then by region.
pub const COMMON_ENCODINGS: &[TextEncoding] = &[
    enc("UTF-8", "Unicode (UTF-8)"),
    enc("UTF-16LE", "Unicode (UTF-16 LE)"),
    enc("UTF-16BE", "Unicode (UTF-16 BE)"),
    enc("windows-1252", "Western (Windows 1252, ISO 8859-1)"),
    enc("ISO-8859-15", "Western (ISO 8859-15)"),
    enc("macintosh", "Western (Mac Roman)"),
    enc("windows-1250", "Central European (Windows 1250)"),
    enc("ISO-8859-2", "Central European (ISO 8859-2)"),
    enc("windows-1251", "Cyrillic (Windows 1251)"),
    enc("KOI8-R", "Cyrillic (KOI8-R)"),
    enc("KOI8-U", "Cyrillic (KOI8-U)"),
    enc("IBM866", "Cyrillic (CP 866)"),
    enc("windows-1253", "Greek (Windows 1253)"),
    enc("ISO-8859-7", "Greek (ISO 8859-7)"),
    enc("windows-1254", "Turkish (Windows 1254)"),
    enc("windows-1257", "Baltic (Windows 1257)"),
    enc("windows-1255", "Hebrew (Windows 1255)"),
    enc("windows-1256", "Arabic (Windows 1256)"),
    enc("windows-1258", "Vietnamese (Windows 1258)"),
    enc("windows-874", "Thai (Windows 874)"),
    enc("Shift_JIS", "Japanese (Shift JIS)"),
    enc("EUC-JP", "Japanese (EUC-JP)"),
    enc("ISO-2022-JP", "Japanese (ISO-2022-JP)"),
    enc("GBK", "Simplified Chinese (GBK)"),
    enc("gb18030", "Simplified Chinese (GB 18030)"),
    enc("Big5", "Traditional Chinese (Big5)"),
    enc("EUC-KR", "Korean (EUC-KR)"),
];

/// Whether `name` reads bytes two at a time: git treats such files as binary, so their diffs
/// can't be read in it.
pub fn is_utf16(name: &str) -> bool {
    name.eq_ignore_ascii_case("UTF-16LE") || name.eq_ignore_ascii_case("UTF-16BE")
}

/// What the list shows for the encoding called `name`; its name when it isn't listed.
pub fn label_of(name: &str) -> &str {
    COMMON_ENCODINGS
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(name))
        .map_or(name, |e| e.label)
}

/// `bytes` read in the encoding `choice` names (or the guessed one for [`GUESS`]), with any
/// byte it can't read shown as U+FFFD, and the name of the encoding used. A name `encoding_rs`
/// doesn't know reads as UTF-8.
pub fn decode(bytes: &[u8], choice: &str) -> (String, &'static str) {
    let name = if choice == GUESS {
        guess(bytes)
    } else {
        choice
    };
    let encoding = Encoding::for_label(name.as_bytes()).unwrap_or(encoding_rs::UTF_8);
    let (text, _) = encoding.decode_with_bom_removal(bytes);
    (text.into_owned(), encoding.name())
}

/// A diff's `bytes` read in the encoding `choice` names, guessed from its changed and context
/// lines for [`GUESS`]. The diff's own lines are ASCII, so they read the same in any of them.
pub fn decode_diff(bytes: &[u8], choice: &str) -> (String, &'static str) {
    if choice == GUESS {
        let name = guess(&diff_content(bytes));
        return decode(bytes, name);
    }
    decode(bytes, choice)
}

/// The encoding `bytes` were most likely written in: the one its byte order mark names, UTF-16
/// when every other byte is zero, UTF-8 when they are valid UTF-8, else what `chardetng`
/// (Firefox's detector) concludes.
pub fn guess(bytes: &[u8]) -> &'static str {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return encoding.name();
    }
    // Before UTF-8: the zeros of UTF-16 Latin text are valid UTF-8.
    if let Some(utf16) = utf16_without_bom(bytes) {
        return utf16;
    }
    if std::str::from_utf8(bytes).is_ok() {
        return UTF8;
    }
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    detector.guess(None, chardetng::Utf8Detection::Allow).name()
}

/// UTF-16 text of mostly Latin letters has a zero in every other byte.
fn utf16_without_bom(bytes: &[u8]) -> Option<&'static str> {
    let sample = &bytes[..bytes.len().min(4096) & !1];
    if sample.len() < 4 {
        return None;
    }
    let pairs = sample.len() / 2;
    let zeros_at = |parity: usize| {
        sample
            .iter()
            .skip(parity)
            .step_by(2)
            .filter(|b| **b == 0)
            .count()
    };
    let (even, odd) = (zeros_at(0), zeros_at(1));
    if odd * 10 >= pairs * 7 && even * 10 <= pairs {
        Some("UTF-16LE")
    } else if even * 10 >= pairs * 7 && odd * 10 <= pairs {
        Some("UTF-16BE")
    } else {
        None
    }
}

/// The text of a unified diff's changed and context lines, without its headers and markers.
fn diff_content(diff: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(diff.len());
    let mut in_hunk = false;
    for line in diff.split(|b| *b == b'\n') {
        if line.starts_with(b"diff ") {
            in_hunk = false;
        } else if line.starts_with(b"@@") {
            in_hunk = true;
        } else if in_hunk && matches!(line.first(), Some(b' ' | b'+' | b'-')) {
            out.extend_from_slice(&line[1..]);
            out.push(b'\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_encoding_is_known_by_its_name() {
        for listed in COMMON_ENCODINGS {
            let found = Encoding::for_label(listed.name.as_bytes())
                .unwrap_or_else(|| panic!("{} is not an encoding name", listed.name));
            assert_eq!(found.name(), listed.name, "listed under another name");
        }
    }

    #[test]
    fn reads_bytes_in_the_chosen_encoding() {
        let latin1 = b"caf\xe9 \xe0 la cr\xe8me";
        assert_eq!(
            decode(latin1, "windows-1252"),
            ("café à la crème".to_string(), "windows-1252")
        );
        assert_eq!(
            decode(latin1, "UTF-8").0,
            "caf\u{FFFD} \u{FFFD} la cr\u{FFFD}me"
        );
        assert_eq!(decode("già".as_bytes(), "nonsense").0, "già");
        // A byte order mark of the chosen encoding isn't shown.
        assert_eq!(decode(b"\xef\xbb\xbfhi", "UTF-8").0, "hi");
        assert_eq!(decode(b"h\0i\0", "UTF-16LE").0, "hi");
    }

    #[test]
    fn guesses_utf8_byte_order_marks_utf16_and_legacy_encodings() {
        assert_eq!(guess("perché così".as_bytes()), "UTF-8");
        assert_eq!(guess(b"plain ascii"), "UTF-8");
        assert_eq!(guess(b"\xff\xfeh\0i\0"), "UTF-16LE");
        assert_eq!(
            guess(
                "hello world"
                    .encode_utf16()
                    .flat_map(u16::to_be_bytes)
                    .collect::<Vec<_>>()
                    .as_slice()
            ),
            "UTF-16BE"
        );
        let (cyrillic, _, _) =
            encoding_rs::WINDOWS_1251.encode("Привет, как дела? Это проверка кодировки текста.");
        assert_eq!(guess(&cyrillic), "windows-1251");
        let (japanese, _, _) =
            encoding_rs::SHIFT_JIS.encode("これは日本語のテキストです。文字コードを確認します。");
        assert_eq!(guess(&japanese), "Shift_JIS");
    }

    #[test]
    fn guesses_a_diff_from_its_lines_not_its_headers() {
        let mut diff = b"diff --git a/f.txt b/f.txt\nindex 1..2 100644\n--- a/f.txt\n+++ b/f.txt\n@@ -1 +1 @@\n".to_vec();
        let (old, _, _) = encoding_rs::WINDOWS_1252.encode("-Ça a été très difficile à résoudre\n");
        let (new, _, _) =
            encoding_rs::WINDOWS_1252.encode("+Ça a été très facile à résoudre, voilà\n");
        diff.extend_from_slice(&old);
        diff.extend_from_slice(&new);
        let (text, name) = decode_diff(&diff, GUESS);
        assert_eq!(name, "windows-1252");
        assert!(text.contains("+Ça a été très facile"), "{text}");
        assert!(text.starts_with("diff --git a/f.txt b/f.txt\n"));
    }
}
