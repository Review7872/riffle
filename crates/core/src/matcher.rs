//! 匹配器：把一次查询与一个已预处理的名称进行匹配并打分。
//!
//! 规则见 `docs/architecture.md` §7.1。所有得分常量来自 [`crate::ranker`]，
//! 返回 [`RawMatch`] 包含得分、命中类型与用于高亮原名称的字符区间。

use crate::model::{MatchRange, MatchType};
use crate::normalize::{normalize_compact, normalize_text, normalize_with_map};
use crate::pinyin::{PinyinEngine, PronunciationVariant};
use crate::ranker::{
    FUZZY_MAX_SCORE, FUZZY_MIN_SCORE, SCORE_EXACT, SCORE_INITIALS, SCORE_INITIALS_SUBSTRING,
    SCORE_PINYIN_FULL_PREFIX, SCORE_PINYIN_FULL_SUBSTRING, SCORE_PREFIX, SCORE_SUBSTRING,
    SCORE_WORD_INITIALS_SUBSTRING,
};

/// 规范化后的查询。
#[derive(Debug, Clone)]
pub struct Query {
    /// 规范化文本（小写、全角转半角、空白合并，保留单词间空格）。
    pub text: String,
    /// `text` 的字符序列。
    pub chars: Vec<char>,
    /// 紧凑形式：去除空白，`ü` 写作 `v`，用于拼音 / 首字母比较。
    pub compact: String,
    /// `compact` 的字符序列。
    pub compact_chars: Vec<char>,
}

impl Query {
    pub fn new(raw: &str) -> Self {
        let text = normalize_text(raw);
        let compact = normalize_compact(raw);
        let chars = text.chars().collect();
        let compact_chars = compact.chars().collect();
        Self {
            text,
            chars,
            compact,
            compact_chars,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// 预处理后的名称：索引构建时计算一次，搜索时直接比较。
#[derive(Debug, Clone)]
pub struct PreparedName {
    /// 原始显示文本。
    pub text: String,
    /// 规范化文本。
    pub normalized: String,
    /// 规范化文本每个字符对应的原名称 `char` 下标。
    pub normalized_origin: Vec<usize>,
    /// 英文单词首字母串（ASCII 字母数字段的首字符，小写）。
    pub word_initials: String,
    /// `word_initials` 每个字符对应的原名称 `char` 下标。
    pub word_initials_origin: Vec<usize>,
    /// 拼音读音变体（主读音在前）。
    pub variants: Vec<PronunciationVariant>,
}

impl PreparedName {
    pub fn new(text: &str, engine: &PinyinEngine) -> Self {
        let norm = normalize_with_map(text);

        let mut word_initials = String::new();
        let mut word_initials_origin = Vec::new();
        let mut in_word = false;
        for (idx, ch) in text.chars().enumerate() {
            if ch.is_ascii_alphanumeric() {
                if !in_word {
                    word_initials.push(ch.to_ascii_lowercase());
                    word_initials_origin.push(idx);
                }
                in_word = true;
            } else {
                in_word = false;
            }
        }

        Self {
            text: text.to_string(),
            normalized: norm.text,
            normalized_origin: norm.origin,
            word_initials,
            word_initials_origin,
            variants: engine.variants(text),
        }
    }

    /// 原始名称的字符数。
    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }
}

/// 单个名称的匹配结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMatch {
    pub score: u32,
    pub match_type: MatchType,
    pub ranges: Vec<MatchRange>,
}

fn consider(best: &mut Option<RawMatch>, candidate: RawMatch) {
    if best.as_ref().is_none_or(|cur| candidate.score > cur.score) {
        *best = Some(candidate);
    }
}

/// 把规范化字符串中的 `[start, end)` 字符区间映射回原名称字符区间。
fn mapped_range(origin: &[usize], start: usize, end: usize) -> Vec<MatchRange> {
    if start >= end || end > origin.len() {
        return Vec::new();
    }
    let slice = &origin[start..end];
    let lo = *slice.iter().min().unwrap_or(&0);
    let hi = *slice.iter().max().unwrap_or(&lo);
    vec![MatchRange {
        start: lo,
        end: hi + 1,
    }]
}

/// 与 [`mapped_range`] 类似，但保留离散的匹配字符（只合并相邻或重叠的原字符），
/// 用于英文单词首字母匹配：`vsc` 只高亮 `V`、`S`、`C` 三个字母，而不是中间整段文本。
fn mapped_ranges_sparse(origin: &[usize], start: usize, end: usize) -> Vec<MatchRange> {
    if start >= end || end > origin.len() {
        return Vec::new();
    }
    let mut ranges: Vec<MatchRange> = Vec::new();
    for &o in &origin[start..end] {
        if let Some(last) = ranges.last_mut() {
            if o <= last.end {
                last.end = last.end.max(o + 1);
                continue;
            }
        }
        ranges.push(MatchRange {
            start: o,
            end: o + 1,
        });
    }
    ranges
}

/// 模糊子序列匹配：`needle` 的字符按顺序出现在 `hay` 中即可。
/// 得分在 `[FUZZY_MIN_SCORE, FUZZY_MAX_SCORE]` 之间，按匹配跨度紧凑度给分。
fn fuzzy_match(hay: &[char], origin: &[usize], needle: &[char]) -> Option<(u32, Vec<MatchRange>)> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let mut positions = Vec::with_capacity(needle.len());
    let mut cursor = 0usize;
    for &want in needle {
        let offset = hay[cursor..].iter().position(|&c| c == want)?;
        let found = cursor + offset;
        positions.push(found);
        cursor = found + 1;
    }

    let first = positions[0];
    let last = *positions.last()?;
    let span = last - first + 1;
    let compactness = needle.len() as f64 / span as f64;
    let raw = FUZZY_MIN_SCORE as f64 + (FUZZY_MAX_SCORE - FUZZY_MIN_SCORE) as f64 * compactness;
    let score = (raw.round() as u32).clamp(FUZZY_MIN_SCORE, FUZZY_MAX_SCORE);

    let mut ranges: Vec<MatchRange> = Vec::new();
    for &pos in &positions {
        let original = *origin.get(pos)?;
        if let Some(last_range) = ranges.last_mut() {
            if original <= last_range.end {
                last_range.end = last_range.end.max(original + 1);
                continue;
            }
        }
        ranges.push(MatchRange {
            start: original,
            end: original + 1,
        });
    }

    Some((score, ranges))
}

/// 对一个已预处理名称执行全部匹配方式，返回得分最高的结果。
///
/// 非模糊命中（≥ 500 分）永远高于模糊命中（≤ 400 分），
/// 因此只有在前者全部未命中时才计算模糊子序列。
pub fn match_prepared(name: &PreparedName, query: &Query) -> Option<RawMatch> {
    if query.is_empty() {
        return None;
    }

    let mut best: Option<RawMatch> = None;

    // ---- 名称直接匹配：完全 / 前缀 / 子串 ----
    if name.normalized == query.text {
        consider(
            &mut best,
            RawMatch {
                score: SCORE_EXACT,
                match_type: MatchType::Exact,
                ranges: mapped_range(&name.normalized_origin, 0, name.normalized_origin.len()),
            },
        );
    } else if name.normalized.starts_with(query.text.as_str()) {
        consider(
            &mut best,
            RawMatch {
                score: SCORE_PREFIX,
                match_type: MatchType::Prefix,
                ranges: mapped_range(&name.normalized_origin, 0, query.chars.len()),
            },
        );
    } else if let Some(byte_idx) = name.normalized.find(query.text.as_str()) {
        let char_start = name.normalized[..byte_idx].chars().count();
        let char_end = char_start + query.chars.len();
        consider(
            &mut best,
            RawMatch {
                score: SCORE_SUBSTRING,
                match_type: MatchType::Substring,
                ranges: mapped_range(&name.normalized_origin, char_start, char_end),
            },
        );
    }

    let compact = query.compact.as_str();
    let compact_ascii_alnum =
        !compact.is_empty() && compact.bytes().all(|b| b.is_ascii_alphanumeric());

    // ---- 英文单词首字母：vsc / visual studio code ----
    if compact_ascii_alnum && !name.word_initials.is_empty() {
        if name.word_initials.starts_with(compact) {
            consider(
                &mut best,
                RawMatch {
                    score: SCORE_INITIALS,
                    match_type: MatchType::Initials,
                    ranges: mapped_ranges_sparse(&name.word_initials_origin, 0, compact.len()),
                },
            );
        } else if let Some(pos) = name.word_initials.find(compact) {
            consider(
                &mut best,
                RawMatch {
                    score: SCORE_WORD_INITIALS_SUBSTRING,
                    match_type: MatchType::WordInitialsSubstring,
                    ranges: mapped_ranges_sparse(
                        &name.word_initials_origin,
                        pos,
                        pos + compact.len(),
                    ),
                },
            );
        }
    }

    // ---- 拼音：全拼 / 首字母（各读音变体）----
    if !compact.is_empty() && compact.is_ascii() {
        let qlen = compact.len(); // 拼音串只含 ASCII，字节下标即字符下标
        for variant in &name.variants {
            if variant.full.starts_with(compact) {
                consider(
                    &mut best,
                    RawMatch {
                        score: SCORE_PINYIN_FULL_PREFIX,
                        match_type: MatchType::PinyinFullPrefix,
                        ranges: mapped_range(&variant.full_map, 0, qlen),
                    },
                );
            } else if let Some(pos) = variant.full.find(compact) {
                consider(
                    &mut best,
                    RawMatch {
                        score: SCORE_PINYIN_FULL_SUBSTRING,
                        match_type: MatchType::PinyinFullSubstring,
                        ranges: mapped_range(&variant.full_map, pos, pos + qlen),
                    },
                );
            }

            if variant.initials.starts_with(compact) {
                consider(
                    &mut best,
                    RawMatch {
                        score: SCORE_INITIALS,
                        match_type: MatchType::Initials,
                        ranges: mapped_range(&variant.initials_map, 0, qlen),
                    },
                );
            } else if let Some(pos) = variant.initials.find(compact) {
                consider(
                    &mut best,
                    RawMatch {
                        score: SCORE_INITIALS_SUBSTRING,
                        match_type: MatchType::InitialsSubstring,
                        ranges: mapped_range(&variant.initials_map, pos, pos + qlen),
                    },
                );
            }
        }
    }

    // ---- 模糊子序列（仅当没有更高级命中时）----
    if best.is_none() {
        let needle = query.compact_chars.as_slice();

        let normalized_chars: Vec<char> = name.normalized.chars().collect();
        if let Some((score, ranges)) =
            fuzzy_match(&normalized_chars, &name.normalized_origin, needle)
        {
            consider(
                &mut best,
                RawMatch {
                    score,
                    match_type: MatchType::Fuzzy,
                    ranges,
                },
            );
        }

        for variant in &name.variants {
            let full_chars: Vec<char> = variant.full.chars().collect();
            if let Some((score, ranges)) = fuzzy_match(&full_chars, &variant.full_map, needle) {
                consider(
                    &mut best,
                    RawMatch {
                        score,
                        match_type: MatchType::Fuzzy,
                        ranges,
                    },
                );
            }
            let initials_chars: Vec<char> = variant.initials.chars().collect();
            if let Some((score, ranges)) =
                fuzzy_match(&initials_chars, &variant.initials_map, needle)
            {
                consider(
                    &mut best,
                    RawMatch {
                        score,
                        match_type: MatchType::Fuzzy,
                        ranges,
                    },
                );
            }
        }

        if !name.word_initials.is_empty() {
            let chars: Vec<char> = name.word_initials.chars().collect();
            if let Some((score, ranges)) = fuzzy_match(&chars, &name.word_initials_origin, needle) {
                consider(
                    &mut best,
                    RawMatch {
                        score,
                        match_type: MatchType::Fuzzy,
                        ranges,
                    },
                );
            }
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> PinyinEngine {
        PinyinEngine::new()
    }

    fn m(text: &str, query: &str) -> Option<RawMatch> {
        let prepared = PreparedName::new(text, &engine());
        match_prepared(&prepared, &Query::new(query))
    }

    fn text_of(text: &str, ranges: &[MatchRange]) -> String {
        let chars: Vec<char> = text.chars().collect();
        ranges
            .iter()
            .filter_map(|r| chars.get(r.start..r.end))
            .map(|s| s.iter().collect::<String>())
            .collect()
    }

    #[test]
    fn name_exact_prefix_substring() {
        assert_eq!(m("微信", "微信").unwrap().match_type, MatchType::Exact);
        let p = m("微信", "微").unwrap();
        assert_eq!(p.match_type, MatchType::Prefix);
        let s = m("网易云音乐", "云音乐").unwrap();
        assert_eq!(s.match_type, MatchType::Substring);
        assert_eq!(s.score, SCORE_SUBSTRING);
        assert_eq!(text_of("网易云音乐", &s.ranges), "云音乐");
    }

    #[test]
    fn name_ranges_map_back_to_original_chars() {
        let hit = m("网易云音乐", "音乐").unwrap();
        assert_eq!(hit.ranges, vec![MatchRange { start: 3, end: 5 }]);
        assert_eq!(text_of("网易云音乐", &hit.ranges), "音乐");
    }

    #[test]
    fn pinyin_initials_and_full() {
        let hit = m("网易云音乐", "wyyy").unwrap();
        assert_eq!(hit.match_type, MatchType::Initials);
        assert_eq!(hit.score, SCORE_INITIALS);
        assert_eq!(hit.ranges, vec![MatchRange { start: 0, end: 4 }]);
        assert_eq!(text_of("网易云音乐", &hit.ranges), "网易云音");

        let full = m("网易云音乐", "wangyiyun").unwrap();
        assert_eq!(full.match_type, MatchType::PinyinFullPrefix);
        assert_eq!(full.score, SCORE_PINYIN_FULL_PREFIX);
        assert_eq!(text_of("网易云音乐", &full.ranges), "网易云");

        let mid = m("网易云音乐", "yinyue").unwrap();
        assert_eq!(mid.match_type, MatchType::PinyinFullSubstring);
        assert_eq!(mid.score, SCORE_PINYIN_FULL_SUBSTRING);
        assert_eq!(text_of("网易云音乐", &mid.ranges), "音乐");

        // "yy" 不是首字母串 "wyyy" 的前缀，而是中间子串
        let init_mid = m("网易云音乐", "yy").unwrap();
        assert_eq!(init_mid.match_type, MatchType::InitialsSubstring);
        assert_eq!(init_mid.score, SCORE_INITIALS_SUBSTRING);
        assert_eq!(text_of("网易云音乐", &init_mid.ranges), "易云");
    }

    #[test]
    fn pinyin_spaces_in_query_are_ignored() {
        let hit = m("网易云音乐", "wang yi yun").unwrap();
        assert_eq!(hit.match_type, MatchType::PinyinFullPrefix);
    }

    #[test]
    fn english_name_substring_and_word_initials() {
        let code = m("Visual Studio Code", "code").unwrap();
        assert_eq!(code.match_type, MatchType::Substring);
        assert_eq!(text_of("Visual Studio Code", &code.ranges), "Code");

        let vsc = m("Visual Studio Code", "vsc").unwrap();
        assert_eq!(vsc.match_type, MatchType::Initials);
        assert_eq!(vsc.score, SCORE_INITIALS);
        assert_eq!(text_of("Visual Studio Code", &vsc.ranges), "VSC");

        let visual = m("Visual Studio Code", "visual").unwrap();
        assert_eq!(visual.match_type, MatchType::Prefix);
        assert_eq!(visual.score, SCORE_PREFIX);
    }

    #[test]
    fn vscode_matches_via_fuzzy() {
        let hit = m("Visual Studio Code", "vscode").unwrap();
        assert_eq!(hit.match_type, MatchType::Fuzzy);
        assert!(hit.score >= FUZZY_MIN_SCORE && hit.score <= FUZZY_MAX_SCORE);
    }

    #[test]
    fn polyphonic_variants_match() {
        assert_eq!(m("重庆", "cq").unwrap().match_type, MatchType::Initials);
        assert_eq!(m("重庆", "zq").unwrap().match_type, MatchType::Initials);
        assert_eq!(
            m("重庆", "chongqing").unwrap().match_type,
            MatchType::PinyinFullPrefix
        );

        assert!(m("银行", "yh").is_some());
        assert!(m("银行", "yx").is_some());
        assert!(m("长城", "cc").is_some());
        assert!(m("长城", "zc").is_some());
        assert!(m("音乐", "yinyue").is_some());
    }

    #[test]
    fn fuzzy_subsequence_matches_missing_letters() {
        // "wxin" 不是"微信"全拼 "weixin" 的子串，但字符按顺序出现（漏了 e）
        let hit = m("微信", "wxin").unwrap();
        assert_eq!(hit.match_type, MatchType::Fuzzy);
        assert!(hit.score >= FUZZY_MIN_SCORE && hit.score <= FUZZY_MAX_SCORE);
        assert_eq!(text_of("微信", &hit.ranges), "微信");

        // "wyy" 是首字母 "wyyy" 的前缀，属于更高级的首字母命中
        let prefix = m("网易云音乐", "wyy").unwrap();
        assert_eq!(prefix.match_type, MatchType::Initials);
        assert_eq!(prefix.score, SCORE_INITIALS);
    }

    #[test]
    fn no_match_returns_none() {
        assert!(m("微信", "zzzz").is_none());
        assert!(m("WeChat", "").is_none());
    }

    #[test]
    fn initials_substring_in_middle() {
        let hit = m("网易云音乐", "yyy").unwrap();
        // "yyy" 是 initials "wyyy" 的子串，同时也是首字母前缀？不是，wyyy 不以 yyy 开头
        assert_eq!(hit.match_type, MatchType::InitialsSubstring);
        assert_eq!(hit.score, SCORE_INITIALS_SUBSTRING);
        assert_eq!(text_of("网易云音乐", &hit.ranges), "易云音");
    }

    #[test]
    fn word_initials_substring() {
        let hit = m("Visual Studio Code", "sc").unwrap();
        assert_eq!(hit.match_type, MatchType::WordInitialsSubstring);
        assert_eq!(hit.score, SCORE_WORD_INITIALS_SUBSTRING);
        assert_eq!(text_of("Visual Studio Code", &hit.ranges), "SC");
        // vsc 前缀匹配只高亮三个首字母，而不是整段文本
        let vsc = m("Visual Studio Code", "vsc").unwrap();
        assert_eq!(text_of("Visual Studio Code", &vsc.ranges), "VSC");
        assert_eq!(
            vsc.ranges,
            vec![
                MatchRange { start: 0, end: 1 },
                MatchRange { start: 7, end: 8 },
                MatchRange { start: 14, end: 15 },
            ]
        );
    }

    #[test]
    fn mixed_name_initials() {
        let hit = m("QQ音乐", "qqyy").unwrap();
        assert_eq!(hit.match_type, MatchType::Initials);
        assert_eq!(hit.ranges, vec![MatchRange { start: 0, end: 4 }]);
    }
}
