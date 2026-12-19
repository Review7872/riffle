//! 查询与名称规范化。
//!
//! 规则（见 `docs/architecture.md` §6.3）：
//! - 转小写（Unicode `to_lowercase`）
//! - 全角 ASCII（`！`..`～`）与全角空格转半角
//! - 连续空白合并为一个空格并去除首尾空白
//!
//! `normalize_with_map` 额外返回"规范化后每个字符来自原字符串的第几个字符"，
//! 供匹配器把命中位置映射回原始显示名以生成高亮区间。

/// 规范化后的文本及其到原始字符下标的映射。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedText {
    /// 规范化后的文本。
    pub text: String,
    /// 与 `text` 的每个 `char` 一一对应：该字符来自原字符串的第几个 `char`（0 起）。
    pub origin: Vec<usize>,
}

/// 把全角 ASCII / 全角空格映射为半角，其余字符原样返回。
fn map_fullwidth(ch: char) -> char {
    match ch {
        '\u{3000}' => ' ',
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
        other => other,
    }
}

/// 规范化文本，并记录每个规范化字符的原始字符下标。
pub fn normalize_with_map(input: &str) -> NormalizedText {
    let mut text = String::new();
    let mut origin: Vec<usize> = Vec::new();
    let mut prev_was_space = true; // 同时用于跳过开头空白

    for (orig_idx, ch) in input.chars().enumerate() {
        let mapped = map_fullwidth(ch);
        if mapped.is_whitespace() {
            if !prev_was_space {
                text.push(' ');
                origin.push(orig_idx);
                prev_was_space = true;
            }
            continue;
        }
        prev_was_space = false;
        for lower in mapped.to_lowercase() {
            text.push(lower);
            origin.push(orig_idx);
        }
    }

    // 去掉结尾因合并空白留下的那个空格
    if text.ends_with(' ') {
        text.pop();
        origin.pop();
    }

    NormalizedText { text, origin }
}

/// 规范化名称或一般查询文本（保留必要的单词间空格）。
pub fn normalize_text(input: &str) -> String {
    normalize_with_map(input).text
}

/// 规范化用于拼音/首字母比较的紧凑查询：去空白，`ü` 统一写作 `v`。
pub fn normalize_compact(input: &str) -> String {
    normalize_with_map(input)
        .text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == 'ü' { 'v' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowercases_and_collapses_spaces() {
        assert_eq!(
            normalize_text("  Visual   Studio\tCode "),
            "visual studio code"
        );
    }

    #[test]
    fn maps_fullwidth() {
        assert_eq!(normalize_text("ＶＳＣ　ＣＯＤＥ！"), "vsc code!");
    }

    #[test]
    fn keeps_chinese() {
        assert_eq!(normalize_text(" 网易云音乐 "), "网易云音乐");
    }

    #[test]
    fn origin_map_tracks_original_char_indices() {
        let n = normalize_with_map("  Ａb  中 ");
        assert_eq!(n.text, "ab 中");
        // 原字符串: [0]' ' [1]' ' [2]'Ａ' [3]'b' [4]' ' [5]' ' [6]'中' [7]' '
        assert_eq!(n.origin, vec![2, 3, 4, 6]);
    }

    #[test]
    fn compact_removes_spaces_and_normalizes_umlaut() {
        assert_eq!(normalize_compact(" lü  se "), "lvse");
        assert_eq!(normalize_compact("Wang Yi Yun"), "wangyiyun");
    }

    #[test]
    fn blank_stays_blank() {
        assert_eq!(normalize_text("   \t "), "");
    }
}
