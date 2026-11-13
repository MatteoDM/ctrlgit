//! Hex dump diffing engine for binary files in CtrlGit.
//! Compares raw byte buffers and generates aligned 16-byte rows for side-by-side
//! and unified hex dump rendering with byte-level change tracking.

use gix::diff::blob::{Algorithm, Diff, InternedInput, TokenSource};
use serde::{Deserialize, Serialize};

/// Type of change for an individual byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ByteDiffKind {
    Unchanged,
    Modified,
    Added,
    Removed,
}

/// A single byte and its diff status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HexByte {
    pub byte: u8,
    pub kind: ByteDiffKind,
}

/// A 16-byte row in a hex dump.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HexRow {
    /// Byte offset in the file (e.g. 0x00000000, 0x00000010, ...)
    pub offset: usize,
    /// 1 to 16 bytes for this row.
    pub bytes: Vec<HexByte>,
}

/// Side-by-side row pair (before vs after).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HexRowPair {
    /// None if the row only exists on the new side (insertion gap)
    pub old: Option<HexRow>,
    /// None if the row only exists on the old side (deletion gap)
    pub new: Option<HexRow>,
}

/// A unified hex row: either Unchanged, Removed (`-`), or Added (`+`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnifiedHexRow {
    Unchanged(HexRow),
    Removed(HexRow),
    Added(HexRow),
}

/// Aggregated result of a hex diff comparison.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HexDiffResult {
    pub split_rows: Vec<HexRowPair>,
    pub unified_rows: Vec<UnifiedHexRow>,
    pub old_len: usize,
    pub new_len: usize,
    pub modified_bytes: usize,
    pub added_bytes: usize,
    pub removed_bytes: usize,
    /// Only the first [`HEX_DIFF_MAX_BYTES`] of each side are compared and shown.
    pub truncated: bool,
}

/// How much of each side the hex view compares: every byte becomes two rows' worth of memory
/// (side by side and unified), so a 100 MB binary would hold gigabytes on the UI thread.
pub const HEX_DIFF_MAX_BYTES: usize = 4 * 1024 * 1024;

struct Blocks<'a>(&'a [&'a [u8]]);

impl<'a> TokenSource for Blocks<'a> {
    type Token = &'a [u8];
    type Tokenizer = std::iter::Copied<std::slice::Iter<'a, &'a [u8]>>;
    fn tokenize(&self) -> Self::Tokenizer {
        self.0.iter().copied()
    }
    fn estimate_tokens(&self) -> u32 {
        self.0.len() as u32
    }
}

/// Checks if a file path has an extension typically associated with binary files.
pub fn is_binary_path(path: &str) -> bool {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(
        ext.as_str(),
        "bin"
            | "dat"
            | "sqlite"
            | "sqlite3"
            | "db"
            | "wasm"
            | "exe"
            | "dll"
            | "so"
            | "dylib"
            | "class"
            | "pyc"
            | "o"
            | "a"
            | "lib"
            | "iso"
            | "zip"
            | "gz"
            | "tar"
            | "bz2"
            | "xz"
            | "7z"
            | "pdf"
            | "mp3"
            | "mp4"
            | "wav"
            | "ogg"
            | "flac"
            | "avi"
            | "mkv"
            | "mov"
            | "woff"
            | "woff2"
            | "ttf"
            | "eot"
            | "otf"
            | "pak"
            | "parquet"
            | "arrow"
            | "feather"
            | "pkl"
            | "npy"
            | "npz"
    )
}

/// Checks if a byte slice contains null bytes in the first 8 KB (git standard heuristic).
pub fn is_binary_content(bytes: &[u8]) -> bool {
    let check_len = bytes.len().min(8192);
    bytes[..check_len].contains(&0)
}

/// Whether git's diff text says the file is binary: a line of its own `Binary files a/x and b/x
/// differ`, or the `GIT binary patch` of `--binary`. Only git's own lines count: a line of the
/// file is `+`, `-` or ` ` and then its text, so "…whose names only differ" in a Doxygen
/// configuration is not one.
pub fn is_binary_diff_text(diff: &str) -> bool {
    diff.lines().any(|line| {
        let line = line.strip_suffix('\r').unwrap_or(line);
        line == "GIT binary patch"
            || (line.starts_with("Binary files ") && line.ends_with(" differ"))
    })
}

/// Whether a diff only changes a Git LFS pointer: every line of the file it shows is a line of a
/// pointer (`version https://git-lfs.github.com/spec/…`, `oid sha256:…`, `size …`, `ext-…`), with
/// the version there and an `oid` added or removed. The file itself is in LFS, and its two
/// versions are compared as bytes, read from the LFS cache. A text that only quotes a pointer (a
/// README) has other lines and stays a text.
pub fn is_lfs_pointer_diff(diff: &str) -> bool {
    let (mut version, mut oid_changed) = (false, false);
    let mut in_hunk = false;
    for line in diff.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.starts_with("@@") {
            in_hunk = true;
            continue;
        }
        if !in_hunk || line.starts_with('\\') {
            continue;
        }
        let (sign, text) = line.split_at(line.len().min(1));
        if !matches!(sign, "+" | "-" | " ") {
            // A header line, between the hunks of two files.
            in_hunk = false;
            continue;
        }
        if text.starts_with("version https://git-lfs.github.com/spec/") {
            version = true;
        } else if text.starts_with("oid sha256:") {
            oid_changed |= sign != " ";
        } else if !(text.starts_with("size ") || text.starts_with("ext-")) {
            return false;
        }
    }
    version && oid_changed
}

/// Formats a byte offset as an 8-digit hexadecimal string (e.g. `00000010:`).
pub fn format_hex_offset(offset: usize) -> String {
    format!("{:08x}:", offset)
}

/// Formats a byte as a two-digit lowercase hex string.
pub fn format_byte_hex(byte: u8) -> String {
    format!("{:02x}", byte)
}

/// Formats a byte into a printable ASCII char or middle dot `·`.
pub fn format_ascii_char(byte: u8) -> char {
    if (0x20..=0x7E).contains(&byte) {
        byte as char
    } else {
        '·'
    }
}

/// Formats a byte count into a readable string (B, KB, MB).
pub fn format_byte_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Computes the hex diff between two optional byte slices.
pub fn compute_hex_diff(old_bytes: Option<&[u8]>, new_bytes: Option<&[u8]>) -> HexDiffResult {
    let old_len = old_bytes.map_or(0, |b| b.len());
    let new_len = new_bytes.map_or(0, |b| b.len());
    let truncated = old_len > HEX_DIFF_MAX_BYTES || new_len > HEX_DIFF_MAX_BYTES;
    let old_bytes = old_bytes.map(|b| &b[..b.len().min(HEX_DIFF_MAX_BYTES)]);
    let new_bytes = new_bytes.map(|b| &b[..b.len().min(HEX_DIFF_MAX_BYTES)]);

    let mut split_rows = Vec::new();
    let mut unified_rows = Vec::new();
    let mut modified_bytes = 0;
    let mut added_bytes = 0;
    let mut removed_bytes = 0;

    match (old_bytes, new_bytes) {
        (None, None) => {}
        (None, Some(new_slice)) => {
            added_bytes = new_len;
            let mut offset = 0;
            for chunk in new_slice.chunks(16) {
                let bytes = chunk
                    .iter()
                    .map(|&b| HexByte {
                        byte: b,
                        kind: ByteDiffKind::Added,
                    })
                    .collect();
                let row = HexRow { offset, bytes };
                split_rows.push(HexRowPair {
                    old: None,
                    new: Some(row.clone()),
                });
                unified_rows.push(UnifiedHexRow::Added(row));
                offset += chunk.len();
            }
        }
        (Some(old_slice), None) => {
            removed_bytes = old_len;
            let mut offset = 0;
            for chunk in old_slice.chunks(16) {
                let bytes = chunk
                    .iter()
                    .map(|&b| HexByte {
                        byte: b,
                        kind: ByteDiffKind::Removed,
                    })
                    .collect();
                let row = HexRow { offset, bytes };
                split_rows.push(HexRowPair {
                    old: Some(row.clone()),
                    new: None,
                });
                unified_rows.push(UnifiedHexRow::Removed(row));
                offset += chunk.len();
            }
        }
        (Some(old_slice), Some(new_slice)) => {
            if old_len == new_len {
                let mut offset = 0;
                for (old_chunk, new_chunk) in old_slice.chunks(16).zip(new_slice.chunks(16)) {
                    let mut old_row_bytes = Vec::with_capacity(old_chunk.len());
                    let mut new_row_bytes = Vec::with_capacity(new_chunk.len());
                    let mut row_has_diff = false;

                    for (&ob, &nb) in old_chunk.iter().zip(new_chunk.iter()) {
                        if ob == nb {
                            old_row_bytes.push(HexByte {
                                byte: ob,
                                kind: ByteDiffKind::Unchanged,
                            });
                            new_row_bytes.push(HexByte {
                                byte: nb,
                                kind: ByteDiffKind::Unchanged,
                            });
                        } else {
                            row_has_diff = true;
                            modified_bytes += 1;
                            old_row_bytes.push(HexByte {
                                byte: ob,
                                kind: ByteDiffKind::Modified,
                            });
                            new_row_bytes.push(HexByte {
                                byte: nb,
                                kind: ByteDiffKind::Modified,
                            });
                        }
                    }

                    let old_row = HexRow {
                        offset,
                        bytes: old_row_bytes,
                    };
                    let new_row = HexRow {
                        offset,
                        bytes: new_row_bytes,
                    };

                    split_rows.push(HexRowPair {
                        old: Some(old_row.clone()),
                        new: Some(new_row.clone()),
                    });

                    if row_has_diff {
                        unified_rows.push(UnifiedHexRow::Removed(old_row));
                        unified_rows.push(UnifiedHexRow::Added(new_row));
                    } else {
                        unified_rows.push(UnifiedHexRow::Unchanged(new_row));
                    }
                    offset += old_chunk.len();
                }
            } else {
                let old_chunks: Vec<&[u8]> = old_slice.chunks(16).collect();
                let new_chunks: Vec<&[u8]> = new_slice.chunks(16).collect();

                let input = InternedInput::new(Blocks(&old_chunks), Blocks(&new_chunks));
                let diff = Diff::compute(Algorithm::Myers, &input);

                let mut old_idx = 0;
                let mut new_idx = 0;

                for hunk in diff.hunks() {
                    let before_start = hunk.before.start as usize;
                    let before_end = hunk.before.end as usize;
                    let after_start = hunk.after.start as usize;
                    let after_end = hunk.after.end as usize;

                    // Unchanged blocks before this hunk
                    while old_idx < before_start && new_idx < after_start {
                        let chunk = old_chunks[old_idx];
                        let offset = old_idx * 16;
                        let bytes: Vec<HexByte> = chunk
                            .iter()
                            .map(|&b| HexByte {
                                byte: b,
                                kind: ByteDiffKind::Unchanged,
                            })
                            .collect();
                        let row = HexRow { offset, bytes };
                        split_rows.push(HexRowPair {
                            old: Some(row.clone()),
                            new: Some(row.clone()),
                        });
                        unified_rows.push(UnifiedHexRow::Unchanged(row));
                        old_idx += 1;
                        new_idx += 1;
                    }

                    let count_old = before_end - before_start;
                    let count_new = after_end - after_start;
                    let common = count_old.min(count_new);

                    // Overlapping changed blocks: byte-by-byte comparison
                    for i in 0..common {
                        let o_chunk = old_chunks[before_start + i];
                        let n_chunk = new_chunks[after_start + i];
                        let o_offset = (before_start + i) * 16;
                        let n_offset = (after_start + i) * 16;

                        let mut o_bytes = Vec::with_capacity(o_chunk.len());
                        let mut n_bytes = Vec::with_capacity(n_chunk.len());
                        let byte_common = o_chunk.len().min(n_chunk.len());

                        for b in 0..byte_common {
                            let ob = o_chunk[b];
                            let nb = n_chunk[b];
                            if ob == nb {
                                o_bytes.push(HexByte {
                                    byte: ob,
                                    kind: ByteDiffKind::Unchanged,
                                });
                                n_bytes.push(HexByte {
                                    byte: nb,
                                    kind: ByteDiffKind::Unchanged,
                                });
                            } else {
                                modified_bytes += 1;
                                o_bytes.push(HexByte {
                                    byte: ob,
                                    kind: ByteDiffKind::Modified,
                                });
                                n_bytes.push(HexByte {
                                    byte: nb,
                                    kind: ByteDiffKind::Modified,
                                });
                            }
                        }
                        if o_chunk.len() > byte_common {
                            for &ob in &o_chunk[byte_common..] {
                                removed_bytes += 1;
                                o_bytes.push(HexByte {
                                    byte: ob,
                                    kind: ByteDiffKind::Removed,
                                });
                            }
                        }
                        if n_chunk.len() > byte_common {
                            for &nb in &n_chunk[byte_common..] {
                                added_bytes += 1;
                                n_bytes.push(HexByte {
                                    byte: nb,
                                    kind: ByteDiffKind::Added,
                                });
                            }
                        }

                        let o_row = HexRow {
                            offset: o_offset,
                            bytes: o_bytes,
                        };
                        let n_row = HexRow {
                            offset: n_offset,
                            bytes: n_bytes,
                        };
                        split_rows.push(HexRowPair {
                            old: Some(o_row.clone()),
                            new: Some(n_row.clone()),
                        });
                        unified_rows.push(UnifiedHexRow::Removed(o_row));
                        unified_rows.push(UnifiedHexRow::Added(n_row));
                    }

                    // Extra blocks in old (Removed)
                    if count_old > common {
                        for i in common..count_old {
                            let o_chunk = old_chunks[before_start + i];
                            let o_offset = (before_start + i) * 16;
                            removed_bytes += o_chunk.len();
                            let o_bytes = o_chunk
                                .iter()
                                .map(|&b| HexByte {
                                    byte: b,
                                    kind: ByteDiffKind::Removed,
                                })
                                .collect();
                            let o_row = HexRow {
                                offset: o_offset,
                                bytes: o_bytes,
                            };
                            split_rows.push(HexRowPair {
                                old: Some(o_row.clone()),
                                new: None,
                            });
                            unified_rows.push(UnifiedHexRow::Removed(o_row));
                        }
                    }

                    // Extra blocks in new (Added)
                    if count_new > common {
                        for i in common..count_new {
                            let n_chunk = new_chunks[after_start + i];
                            let n_offset = (after_start + i) * 16;
                            added_bytes += n_chunk.len();
                            let n_bytes = n_chunk
                                .iter()
                                .map(|&b| HexByte {
                                    byte: b,
                                    kind: ByteDiffKind::Added,
                                })
                                .collect();
                            let n_row = HexRow {
                                offset: n_offset,
                                bytes: n_bytes,
                            };
                            split_rows.push(HexRowPair {
                                old: None,
                                new: Some(n_row.clone()),
                            });
                            unified_rows.push(UnifiedHexRow::Added(n_row));
                        }
                    }

                    old_idx = before_end;
                    new_idx = after_end;
                }

                // Remaining equal blocks
                while old_idx < old_chunks.len() && new_idx < new_chunks.len() {
                    let chunk = old_chunks[old_idx];
                    let offset = old_idx * 16;
                    let bytes: Vec<HexByte> = chunk
                        .iter()
                        .map(|&b| HexByte {
                            byte: b,
                            kind: ByteDiffKind::Unchanged,
                        })
                        .collect();
                    let row = HexRow { offset, bytes };
                    split_rows.push(HexRowPair {
                        old: Some(row.clone()),
                        new: Some(row.clone()),
                    });
                    unified_rows.push(UnifiedHexRow::Unchanged(row));
                    old_idx += 1;
                    new_idx += 1;
                }
            }
        }
    }

    HexDiffResult {
        split_rows,
        unified_rows,
        old_len,
        new_len,
        modified_bytes,
        added_bytes,
        removed_bytes,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_of_lfs_pointers_is_told_apart() {
        let pointer_diff = "diff --git a/a.csv b/a.csv\n--- a/a.csv\n+++ b/a.csv\n@@ -1,3 +1,3 @@\n version https://git-lfs.github.com/spec/v1\n-oid sha256:aaaa\n-size 10\n+oid sha256:bbbb\n+size 12\n";
        assert!(is_lfs_pointer_diff(pointer_diff));
        let added = "@@ -0,0 +1,3 @@\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:bbbb\n+size 12\n";
        assert!(is_lfs_pointer_diff(added));
        assert!(!is_lfs_pointer_diff(
            "@@ -1 +1 @@\n-oid sha256: in a note\n+something else\n"
        ));
        // A README that quotes a pointer is a text.
        assert!(!is_lfs_pointer_diff(
            "@@ -1,2 +1,5 @@\n # Storage\n+A pointer looks like this:\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:bbbb\n+size 12\n"
        ));
    }

    #[test]
    fn a_huge_binary_is_compared_on_its_first_bytes_only() {
        let old = vec![0u8; HEX_DIFF_MAX_BYTES + 1000];
        let mut new = old.clone();
        new[10] = 1;
        let result = compute_hex_diff(Some(&old), Some(&new));
        assert!(result.truncated);
        assert_eq!(result.old_len, old.len(), "the real sizes are reported");
        assert_eq!(result.split_rows.len(), HEX_DIFF_MAX_BYTES / 16);
        assert_eq!(result.modified_bytes, 1);
        assert!(!compute_hex_diff(Some(b"ab"), Some(b"ac")).truncated);
    }

    #[test]
    fn test_format_ascii() {
        assert_eq!(format_ascii_char(b'A'), 'A');
        assert_eq!(format_ascii_char(b' '), ' ');
        assert_eq!(format_ascii_char(0), '·');
        assert_eq!(format_ascii_char(255), '·');
    }

    #[test]
    fn test_same_length_hex_diff() {
        let old = b"Hello World!\x00\x01\x02\x03";
        let new = b"Hello World?\x00\x09\x02\x03";
        let res = compute_hex_diff(Some(old), Some(new));
        assert_eq!(res.old_len, 16);
        assert_eq!(res.new_len, 16);
        assert_eq!(res.modified_bytes, 2);
        assert_eq!(res.added_bytes, 0);
        assert_eq!(res.removed_bytes, 0);
        assert_eq!(res.split_rows.len(), 1);
        assert_eq!(res.unified_rows.len(), 2);
    }

    #[test]
    fn test_added_and_deleted_hex_diff() {
        let data = b"Test binary file content 1234567890";
        let added = compute_hex_diff(None, Some(data));
        assert_eq!(added.added_bytes, data.len());
        assert_eq!(added.removed_bytes, 0);
        assert_eq!(added.modified_bytes, 0);
        assert!(!added.split_rows.is_empty());

        let deleted = compute_hex_diff(Some(data), None);
        assert_eq!(deleted.removed_bytes, data.len());
        assert_eq!(deleted.added_bytes, 0);
        assert_eq!(deleted.modified_bytes, 0);
        assert!(!deleted.split_rows.is_empty());
    }

    #[test]
    fn test_different_length_hex_diff() {
        let old = b"0123456789abcdefABCDEF0123456789";
        let new = b"0123456789abcdefEXTRA_DATA_BLOCKS_HERE_ABCDEF0123456789";
        let res = compute_hex_diff(Some(old), Some(new));
        assert!(res.new_len > res.old_len);
        assert!(res.added_bytes > 0 || res.modified_bytes > 0);
    }

    #[test]
    fn test_is_binary_helpers() {
        assert!(is_binary_path("module.wasm"));
        assert!(is_binary_path("database.sqlite"));
        assert!(!is_binary_path("main.rs"));

        assert!(is_binary_content(b"hello\x00world"));
        assert!(!is_binary_content(b"hello world without null bytes"));

        assert!(is_binary_diff_text("Binary files a and b differ\n"));
        assert!(!is_binary_diff_text("@@ -1,3 +1,3 @@\n"));
        assert!(is_binary_diff_text(
            "diff --git a/x b/x\nindex 1..2 100644\nBinary files a/x and b/x differ\r\n"
        ));
        assert!(is_binary_diff_text(
            "diff --git a/x b/x\nindex 1..2 100644\nGIT binary patch\nliteral 5\n"
        ));
        // A Doxygen configuration: the file's own words, not git's.
        assert!(!is_binary_diff_text(
            "@@ -494,3 +494,3 @@\n # allowed. This is useful if you have classes or files whose names only differ\n-A = NO\n+A = YES\n"
        ));
        assert!(!is_binary_diff_text(
            "@@ -1 +1 @@\n-Binary files a/x and b/x differ\n+GIT binary patch\n"
        ));
    }
}
