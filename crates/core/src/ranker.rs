//! 排序器：命中基础分常量、综合分计算与结果排序规则。
//!
//! 初始常量见 `docs/architecture.md` §7.1 / §7.2，集中在此便于调优与测试。

use crate::model::{Item, MatchRange, MatchType, NameField};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// 名称完全匹配。
pub const SCORE_EXACT: u32 = 1000;
/// 名称前缀。
pub const SCORE_PREFIX: u32 = 850;
/// 拼音首字母 / 英文单词首字母精确或前缀。
pub const SCORE_INITIALS: u32 = 780;
/// 全拼前缀。
pub const SCORE_PINYIN_FULL_PREFIX: u32 = 740;
/// 名称子串。
pub const SCORE_SUBSTRING: u32 = 620;
/// 全拼子串。
pub const SCORE_PINYIN_FULL_SUBSTRING: u32 = 560;
/// 拼音首字母子串。
pub const SCORE_INITIALS_SUBSTRING: u32 = 520;
/// 英文单词首字母子串。
pub const SCORE_WORD_INITIALS_SUBSTRING: u32 = 500;
/// 模糊子序列得分下限。
pub const FUZZY_MIN_SCORE: u32 = 200;
/// 模糊子序列得分上限（恒低于任何非模糊命中）。
pub const FUZZY_MAX_SCORE: u32 = 400;

/// 综合分：基础分 + frecency 加成。
pub fn combine(base_score: u32, frecency_bonus: f64) -> f64 {
    base_score as f64 + frecency_bonus
}

/// 排序比较：综合分高者优先 → 基础分高者优先 → 名称更短者优先 → 不区分大小写的字典序。
///
/// 返回值可直接用于升序 `sort_by`（`Less` 表示 `a` 排在 `b` 前面）。
pub fn compare_scores(
    a_score: f64,
    a_base: u32,
    a_name: &str,
    b_score: f64,
    b_base: u32,
    b_name: &str,
) -> Ordering {
    b_score
        .partial_cmp(&a_score)
        .unwrap_or(Ordering::Equal)
        .then_with(|| b_base.cmp(&a_base))
        .then_with(|| a_name.chars().count().cmp(&b_name.chars().count()))
        .then_with(|| a_name.to_lowercase().cmp(&b_name.to_lowercase()))
}

/// 一条搜索结果：条目信息 + 命中详情。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub item: Item,
    /// 命中类型的基础分。
    pub base_score: u32,
    /// frecency 加成（0..=300）。
    pub frecency_bonus: f64,
    /// 综合分 = base_score + frecency_bonus。
    pub score: f64,
    pub match_type: MatchType,
    /// 命中发生在哪个名称字段上。
    pub matched_field: NameField,
    /// 高亮区间（相对于 `item.name_text(matched_field)` 的 `char` 下标）。
    pub ranges: Vec<MatchRange>,
}

impl SearchHit {
    /// 用于排序与展示的命中名称文本。
    pub fn matched_name(&self) -> &str {
        self.item.name_text(self.matched_field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(a: (f64, u32, &str), b: (f64, u32, &str)) -> bool {
        compare_scores(a.0, a.1, a.2, b.0, b.1, b.2) == Ordering::Less
    }

    #[test]
    fn higher_score_first() {
        assert!(sorted((900.0, 600, "b"), (800.0, 800, "a")));
    }

    #[test]
    fn equal_score_prefers_higher_base() {
        // 综合分相同：基础分高（更精确的命中等级）在前
        assert!(sorted((900.0, 800, "b"), (900.0, 600, "a")));
    }

    #[test]
    fn equal_score_and_base_prefers_shorter_name() {
        assert!(sorted((800.0, 800, "微信"), (800.0, 800, "微信电脑版")));
    }

    #[test]
    fn final_tie_breaks_case_insensitively() {
        // 等长名称才轮到字典序：alpha < Bravo（不区分大小写）
        assert!(sorted((800.0, 800, "alpha"), (800.0, 800, "Bravo")));
        assert!(!sorted((800.0, 800, "Bravo"), (800.0, 800, "alpha")));
    }

    #[test]
    fn combine_adds_bonus() {
        assert_eq!(combine(780, 150.0), 930.0);
    }
}
