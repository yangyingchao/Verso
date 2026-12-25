//! Chinese word boundaries from a dictionary's headwords. Word selection needs
//! no segmentation model: the longest installed headword covering the touched
//! character wins, and only headwords that can start a longer one are scanned.
use std::ops::Range;

/// Longest word considered. Chinese headwords beyond eight characters are
/// names or phrases, not what a reader long-presses, and dropping them bounds
/// both the lexicon and the forward scan.
pub const MAX_WORD_CHARS: usize = 8;
/// Characters scanned before the touched one for a word start.
const BACKWARD_CHARS: usize = 4;
/// Characters scanned after a word start. A word is at most
/// [`MAX_WORD_CHARS`], so a longer scan cannot match.
const FORWARD_CHARS: usize = MAX_WORD_CHARS;

/// A dictionary's headwords, sorted and deduplicated, for Chinese word
/// selection. Only words of one to [`MAX_WORD_CHARS`] han characters are kept.
///
/// Words are concatenated into one string with an offset per word, so an
/// installed dictionary costs a few megabytes rather than a heap allocation
/// per headword.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lexicon {
    text: String,
    /// Byte offsets into `text`; word `i` ends at `offsets[i + 1]`.
    offsets: Vec<u32>,
}

impl Lexicon {
    /// Builds the lexicon from a dictionary's headwords.
    pub fn new(words: impl IntoIterator<Item = String>) -> Self {
        Self::new_checked(words, &|| true).expect("uncancelled lexicon")
    }

    /// [`Self::new`], returning `None` when `current` turns false while
    /// collecting or building the word list.
    pub fn new_checked(source: impl IntoIterator<Item = String>, current: &impl Fn() -> bool) -> Option<Self> {
        let mut words: Vec<String> = Vec::new();
        for (i, word) in source.into_iter().enumerate() {
            if i.is_multiple_of(4096) && !current() {
                return None;
            }
            if han_char_count(&word).is_some() {
                words.push(word);
            }
        }
        if !current() {
            return None;
        }
        words.sort_unstable();
        if !current() {
            return None;
        }
        words.dedup();
        let references: Vec<&str> = words.iter().map(String::as_str).collect();
        Self::from_sorted(&references, current)
    }

    /// The union of several lexicons, sorted and deduplicated.
    pub fn union<'a>(lexicons: impl IntoIterator<Item = &'a Lexicon>) -> Self {
        Self::union_checked(lexicons, &|| true).expect("uncancelled union")
    }

    /// [`Self::union`], returning `None` when `current` turns false while
    /// collecting or building the merged word list.
    pub fn union_checked<'a>(
        source: impl IntoIterator<Item = &'a Lexicon>,
        current: &impl Fn() -> bool,
    ) -> Option<Self> {
        let mut words: Vec<&str> = Vec::new();
        for lexicon in source {
            if !current() {
                return None;
            }
            words.extend(lexicon.iter());
        }
        if !current() {
            return None;
        }
        words.sort_unstable();
        if !current() {
            return None;
        }
        words.dedup();
        Self::from_sorted(&words, current)
    }

    fn from_sorted(words: &[&str], current: &impl Fn() -> bool) -> Option<Self> {
        let mut text = String::with_capacity(words.iter().map(|word| word.len()).sum());
        let mut offsets = Vec::with_capacity(words.len() + 1);
        for (i, word) in words.iter().enumerate() {
            if i.is_multiple_of(4096) && !current() {
                return None;
            }
            offsets.push(text.len() as u32);
            text.push_str(word);
        }
        offsets.push(text.len() as u32);
        Some(Self { text, offsets })
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    fn word(&self, index: usize) -> &str {
        let start = self.offsets[index] as usize;
        let end = self.offsets[index + 1] as usize;
        &self.text[start..end]
    }

    fn iter(&self) -> impl Iterator<Item = &str> {
        (0..self.len()).map(|index| self.word(index))
    }

    /// The first index whose word is not less than `prefix`.
    fn lower_bound(&self, prefix: &str) -> usize {
        let (mut low, mut high) = (0, self.len());
        while low < high {
            let middle = (low + high) / 2;
            if self.word(middle) < prefix {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    }

    pub fn contains(&self, word: &str) -> bool {
        let at = self.lower_bound(word);
        at < self.len() && self.word(at) == word
    }

    /// Whether any word starts with `prefix`, which prunes a forward scan as
    /// soon as it leaves every headword.
    pub fn has_prefix(&self, prefix: &str) -> bool {
        if prefix.is_empty() {
            return false;
        }
        let at = self.lower_bound(prefix);
        at < self.len() && self.word(at).starts_with(prefix)
    }

    /// The longest word covering byte `at` of `text`, or none. Only han
    /// characters extend a scan, so punctuation and Latin text stop it.
    pub fn longest_match(&self, text: &str, at: usize) -> Option<Range<usize>> {
        if self.is_empty() || text.is_empty() {
            return None;
        }
        let at = at.min(text.len());
        // A touch can land inside a character: match the one it is in.
        let mut touched = at;
        while touched > 0 && !text.is_char_boundary(touched) {
            touched -= 1;
        }
        if touched == text.len() {
            return None;
        }
        let mut starts = vec![touched];
        let mut before = touched;
        for _ in 0..BACKWARD_CHARS {
            if before == 0 {
                break;
            }
            before -= 1;
            while before > 0 && !text.is_char_boundary(before) {
                before -= 1;
            }
            starts.push(before);
        }
        // (characters, start, end); the later start wins a tie, as in the
        // KOReader plugin this follows.
        let mut best: Option<(usize, usize, usize)> = None;
        for start in starts {
            let mut end = start;
            for _ in 0..FORWARD_CHARS {
                let Some(c) = text[end..].chars().next() else { break };
                if !is_han(c) {
                    break;
                }
                end += c.len_utf8();
                let candidate = &text[start..end];
                if !self.has_prefix(candidate) {
                    break;
                }
                if at >= start
                    && at < end
                    && self.contains(candidate)
                    && best.is_none_or(|(chars, best_start, _)| {
                        let found = candidate.chars().count();
                        found > chars || (found == chars && start > best_start)
                    })
                {
                    best = Some((candidate.chars().count(), start, end));
                }
            }
        }
        best.map(|(_, start, end)| start..end)
    }
}

/// Whether `c` is a han ideograph, the only character that can be part of a
/// Chinese word here. Kana and hangul are deliberately excluded.
pub fn is_han(c: char) -> bool {
    matches!(u32::from(c),
        0x3007 | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3134F)
}

/// The number of characters in a word made only of han ideographs, within
/// [`MAX_WORD_CHARS`]; none for anything else.
fn han_char_count(word: &str) -> Option<usize> {
    let mut count = 0;
    for c in word.chars() {
        if !is_han(c) {
            return None;
        }
        count += 1;
        if count > MAX_WORD_CHARS {
            return None;
        }
    }
    (count > 0).then_some(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lexicon(words: &[&str]) -> Lexicon {
        Lexicon::new(words.iter().map(|word| (*word).to_owned()))
    }

    #[test]
    fn keeps_only_one_to_eight_han_characters() {
        let lexicon = lexicon(&["中国", "中国人", "hello", "中国x", "一二三四五六七八九", "一"]);
        assert_eq!(lexicon.iter().collect::<Vec<_>>(), ["一", "中国", "中国人"]);
    }

    #[test]
    fn contains_and_prefix_are_sorted_and_unique() {
        let lexicon = lexicon(&["中国", "中国人", "中国", "人"]);
        assert_eq!(lexicon.len(), 3);
        assert!(lexicon.contains("中国"));
        assert!(lexicon.contains("中国人"));
        assert!(!lexicon.contains("中"));
        assert!(lexicon.has_prefix("中"));
        assert!(lexicon.has_prefix("中国"));
        assert!(!lexicon.has_prefix("中华"));
        assert!(!lexicon.has_prefix(""));
        assert!(Lexicon::default().is_empty());
        assert!(!Lexicon::default().has_prefix("中"));
    }

    #[test]
    fn picks_the_longest_word_covering_the_touch() {
        let lexicon = lexicon(&["中国", "中国人", "人"]);
        let text = "中国人";
        for at in [0, 3, 6] {
            assert_eq!(lexicon.longest_match(text, at), Some(0..9), "touch at {at}");
        }
    }

    #[test]
    fn ignores_a_word_that_does_not_cover_the_touch() {
        let lexicon = lexicon(&["天气"]);
        let text = "天气很好";
        assert_eq!(lexicon.longest_match(text, 0), Some(0..6));
        // 很 is the third character, past the word.
        assert_eq!(lexicon.longest_match(text, 6), None);
    }

    #[test]
    fn prefers_the_later_start_when_lengths_tie() {
        let lexicon = lexicon(&["二三", "三四"]);
        // 三 is at byte 6; 二三 covers it and starts at 3, 三四 starts at 6.
        assert_eq!(lexicon.longest_match("一二三四五", 6), Some(6..12));
    }

    #[test]
    fn non_han_text_and_empty_lexicons_never_match() {
        let lexicon = lexicon(&["中国"]);
        assert_eq!(lexicon.longest_match("hello", 1), None);
        assert_eq!(lexicon.longest_match("，中国。", 0), None);
        assert_eq!(lexicon.longest_match("中国", 6), None);
        assert_eq!(Lexicon::default().longest_match("中国", 0), None);
    }

    #[test]
    fn a_touch_inside_a_character_still_matches_it() {
        let lexicon = lexicon(&["中国"]);
        assert_eq!(lexicon.longest_match("中国", 4), Some(0..6));
    }

    #[test]
    fn han_excludes_kana_and_hangul() {
        assert!(is_han('中'));
        assert!(is_han('〇'));
        assert!(!is_han('あ'));
        assert!(!is_han('ア'));
        assert!(!is_han('한'));
        assert!(!is_han('a'));
    }

    #[test]
    fn union_merges_and_deduplicates() {
        let first = lexicon(&["中国", "人"]);
        let second = lexicon(&["中国", "人民"]);
        let union = Lexicon::union([&first, &second]);
        assert_eq!(union.len(), 3);
        assert!(union.contains("中国"));
        assert!(union.contains("人民"));
        assert!(union.contains("人"));
        assert!(Lexicon::new_checked(["中国".to_owned()], &|| false).is_none());
        assert!(Lexicon::union_checked([&first], &|| false).is_none());
    }
}
