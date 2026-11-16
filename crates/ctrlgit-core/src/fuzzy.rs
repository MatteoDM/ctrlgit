//! Fuzzy string matching and scoring for command palette and quick file search.

/// Computes a fuzzy match score for `pattern` against `text`.
/// Returns `Some(score)` if all characters in `pattern` appear in `text` in order,
/// or `None` if `pattern` is not a subsequence of `text`.
/// A higher score indicates a better match.
pub fn fuzzy_match(pattern: &str, text: &str) -> Option<i32> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Some(0);
    }
    if text.is_empty() {
        return None;
    }

    // Every position below counts characters, in `text_chars` and `text_lower` alike: one
    // lowercase character per character (`str::to_lowercase` can make a text longer, 'İ'
    // becoming two).
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let pat_lower: Vec<char> = pattern.chars().map(lower).collect();
    let text_chars: Vec<char> = text.chars().collect();
    let text_lower: Vec<char> = text_chars.iter().copied().map(lower).collect();

    // Fast check: does text contain all pattern characters in order?
    let mut pat_idx = 0;
    for &tc in &text_lower {
        if tc == pat_lower[pat_idx] {
            pat_idx += 1;
            if pat_idx == pat_lower.len() {
                break;
            }
        }
    }
    if pat_idx < pat_lower.len() {
        return None;
    }

    let mut score = 0i32;

    // Basename identification (after last '/' or '\')
    let basename_idx = text_chars
        .iter()
        .rposition(|c| matches!(c, '/' | '\\'))
        .map_or(0, |i| i + 1);
    let basename_lower: String = text_lower[basename_idx..].iter().collect();
    let pat_str: String = pat_lower.iter().collect();
    let text_str: String = text_lower.iter().collect();

    // Exact & prefix bonuses
    if text_str == pat_str {
        score += 1000;
    } else if basename_lower == pat_str {
        score += 800;
    } else if basename_lower.starts_with(&pat_str) {
        score += 500;
    } else if text_str.starts_with(&pat_str) {
        score += 400;
    } else if basename_lower.contains(&pat_str) {
        score += 300;
    }

    // Check if the pattern can match entirely within the basename
    let can_match_in_basename = {
        let mut p = 0;
        for &tc in &text_lower[basename_idx..] {
            if tc == pat_lower[p] {
                p += 1;
                if p == pat_lower.len() {
                    break;
                }
            }
        }
        p == pat_lower.len()
    };

    let start_search_from = if can_match_in_basename {
        score += 200; // Bonus for matching entirely in filename
        basename_idx
    } else {
        0
    };

    let mut t_idx = start_search_from;
    let mut prev_matched_idx: Option<usize> = None;
    let mut match_score = 0i32;

    for &pc in &pat_lower {
        while t_idx < text_lower.len() && text_lower[t_idx] != pc {
            t_idx += 1;
        }
        if t_idx >= text_lower.len() {
            break;
        }

        match_score += 30; // Base points per matched char

        if let Some(prev) = prev_matched_idx {
            if t_idx == prev + 1 {
                match_score += 25; // Consecutive characters bonus
            } else {
                match_score -= ((t_idx - prev - 1) as i32).min(10); // Gap penalty
            }
        }

        // Word boundary bonus
        if t_idx == 0 || t_idx == basename_idx {
            match_score += 40; // Start of string or basename
        } else {
            let prev_char = text_chars[t_idx - 1];
            // A space and `:` start words too: in a command's title ("Git: Set Upstream") a
            // query for "set" is that word, not the end of "Unset".
            if prev_char == '/'
                || prev_char == '\\'
                || prev_char == '_'
                || prev_char == '-'
                || prev_char == '.'
                || prev_char == ' '
                || prev_char == ':'
            {
                match_score += 35; // Delimiter boundary
            } else if prev_char.is_lowercase() && text_chars[t_idx].is_uppercase() {
                match_score += 35; // CamelCase boundary
            }
        }

        prev_matched_idx = Some(t_idx);
        t_idx += 1;
    }

    // Length penalty: prefer shorter paths when matching similar names
    let len_penalty = (text_chars.len() as i32).min(50);
    score += match_score - len_penalty;

    Some(score)
}

/// Filters and ranks items using fuzzy matching against a pattern.
/// If `pattern` is empty or whitespace-only, all items are returned with score 0 in original order.
pub fn fuzzy_search<'a, T, F>(items: &'a [T], pattern: &str, key_fn: F) -> Vec<(i32, &'a T)>
where
    F: Fn(&'a T) -> &str,
{
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return items.iter().map(|item| (0, item)).collect();
    }
    let mut scored: Vec<(i32, &'a T)> = items
        .iter()
        .filter_map(|item| {
            let key = key_fn(item);
            fuzzy_match(trimmed, key).map(|score| (score, item))
        })
        .collect();
    // Sort descending by score. If scores are equal, sort alphabetically by key.
    scored.sort_by(|(score_a, item_a), (score_b, item_b)| {
        score_b
            .cmp(score_a)
            .then_with(|| key_fn(item_a).cmp(key_fn(item_b)))
    });
    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A word the query starts wins over the same letters inside another word (review
    /// 2026-11-16, M29: Enter ran *Unset Upstream* for "set upstream").
    #[test]
    fn a_query_word_matches_the_start_of_a_word_first() {
        let titles = [
            "Git: Unset Upstream of Current Branch",
            "Git: Set Upstream of Current Branch (no push)…",
        ];
        let ranked = fuzzy_search(&titles, "set upstream", |t| t);
        assert_eq!(*ranked[0].1, titles[1]);
    }

    #[test]
    fn test_empty_pattern_matches_all() {
        assert_eq!(fuzzy_match("", "any/file/path.rs"), Some(0));
        assert_eq!(fuzzy_match("   ", "any/file/path.rs"), Some(0));
    }

    #[test]
    fn test_non_matching_returns_none() {
        assert_eq!(fuzzy_match("xyz", "crates/ctrlgit-ui/src/app.rs"), None);
        assert_eq!(fuzzy_match("abc", ""), None);
    }

    #[test]
    fn test_exact_match_ranks_highest() {
        let score_exact = fuzzy_match("app.rs", "app.rs").unwrap();
        let score_sub = fuzzy_match("app.rs", "crates/ui/src/app.rs").unwrap();
        assert!(score_exact > score_sub);
    }

    #[test]
    fn test_basename_match_ranks_higher_than_path_match() {
        let files = vec![
            "crates/ctrlgit-ui/src/app.rs",
            "crates/application/src/main.rs",
        ];
        let results = fuzzy_search(&files, "app", |s| *s);
        assert_eq!(results.len(), 2);
        // "app.rs" has basename match for "app", should rank first over "application/src/main.rs"
        assert_eq!(*results[0].1, "crates/ctrlgit-ui/src/app.rs");
    }

    #[test]
    fn test_word_boundaries_score_well() {
        let score = fuzzy_match("cgu", "crates/ctrlgit-ui/src/main.rs");
        assert!(score.is_some());
    }

    #[test]
    fn test_case_insensitivity() {
        let score_lower = fuzzy_match("readme", "README.md");
        let score_upper = fuzzy_match("README", "README.md");
        assert!(score_lower.is_some());
        assert!(score_upper.is_some());
    }

    #[test]
    fn paths_in_any_script_match_by_characters() {
        // The folder's name takes more bytes than the whole path has characters.
        assert!(fuzzy_match("a", "日本語/a.rs").is_some());
        assert!(fuzzy_match("日本", "日本語/a.rs").is_some());
        // The file's name counts as such after a folder of non-Latin letters too.
        let files = ["readme/документы.md", "документы/readme.md"];
        let results = fuzzy_search(&files, "readme", |s| *s);
        assert_eq!(*results[0].1, "документы/readme.md");
        // Lowercase 'İ' is two characters: positions stay those of the text.
        assert!(fuzzy_match("t", "İİİİİİİİt").is_some());
        assert!(fuzzy_match("it", "dirİt").is_some());
    }
}
