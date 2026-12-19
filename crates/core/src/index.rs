//! 搜索索引：预计算条目名称的规范化与拼音变体，提供一次完整的搜索。
//!
//! 构建一次（扫描/重扫后），之后每次按键只需线性扫描已预处理的名称。
//! 规则见 `docs/architecture.md` §7、§8。

use crate::matcher::{match_prepared, PreparedName, Query};
use crate::model::{Item, MatchType, NameField, UsageStats};
use crate::pinyin::PinyinEngine;
use crate::ranker::{self, SearchHit};

struct IndexedItem {
    item: Item,
    /// 参与匹配的名称：(字段, 预处理结果)。按 zh → en → original → aliases 顺序，
    /// 同分时靠前的字段优先。
    names: Vec<(NameField, PreparedName)>,
    /// 空查询/展示时使用的首选字段。
    primary_field: NameField,
}

/// 搜索索引。
pub struct SearchIndex {
    entries: Vec<IndexedItem>,
}

impl SearchIndex {
    /// 从条目列表构建索引。
    ///
    /// `build` 不判断启用状态：调用方（`src-tauri` 扫描层）应先合并用户覆盖并
    /// 过滤掉禁用条目，只把生效的条目传入。
    pub fn build(items: Vec<Item>, engine: &PinyinEngine) -> Self {
        let entries = items
            .into_iter()
            .map(|item| {
                let primary_field = item.primary_name_field();
                let mut names: Vec<(NameField, PreparedName)> = Vec::new();
                let mut seen: Vec<String> = Vec::new();

                let mut add = |field: NameField, text: Option<&str>| {
                    let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else {
                        return;
                    };
                    // 相同文本只保留先出现的字段
                    if seen.iter().any(|s| s == text) {
                        return;
                    }
                    seen.push(text.to_string());
                    names.push((field, PreparedName::new(text, engine)));
                };

                add(NameField::Zh, item.names.zh.as_deref());
                add(NameField::En, item.names.en.as_deref());
                add(NameField::Original, Some(item.names.original.as_str()));
                for (i, alias) in item.names.aliases.iter().enumerate() {
                    add(NameField::Alias(i), Some(alias.as_str()));
                }

                IndexedItem {
                    item,
                    names,
                    primary_field,
                }
            })
            .collect();

        Self { entries }
    }

    /// 索引中的条目数量。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 遍历索引中的条目。
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.entries.iter().map(|e| &e.item)
    }

    /// 按稳定 ID 查找条目。
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.entries
            .iter()
            .find(|e| e.item.id == id)
            .map(|e| &e.item)
    }

    /// 执行搜索，返回按综合分排序、最多 `limit` 条的结果。
    ///
    /// - 空查询：返回按 frecency 排序的条目（`MatchType::Empty`）。
    /// - `now` 为当前 Unix 秒，用于计算 frecency 衰减。
    pub fn search(
        &self,
        raw_query: &str,
        usage: &UsageStats,
        now: i64,
        limit: usize,
    ) -> Vec<SearchHit> {
        if limit == 0 || self.entries.is_empty() {
            return Vec::new();
        }
        let query = Query::new(raw_query);
        if query.is_empty() {
            return self.search_empty(usage, now, limit);
        }

        let mut hits: Vec<SearchHit> = Vec::new();
        for entry in &self.entries {
            let mut best: Option<(NameField, crate::matcher::RawMatch)> = None;
            for (field, prepared) in &entry.names {
                if let Some(raw) = match_prepared(prepared, &query) {
                    if best.as_ref().is_none_or(|(_, b)| raw.score > b.score) {
                        best = Some((*field, raw));
                    }
                }
            }

            if let Some((field, raw)) = best {
                let bonus = usage.bonus(&entry.item.id, now);
                hits.push(SearchHit {
                    item: entry.item.clone(),
                    base_score: raw.score,
                    frecency_bonus: bonus,
                    score: ranker::combine(raw.score, bonus),
                    match_type: raw.match_type,
                    matched_field: field,
                    ranges: raw.ranges,
                });
            }
        }

        Self::sort_and_truncate(&mut hits, limit);
        hits
    }

    fn search_empty(&self, usage: &UsageStats, now: i64, limit: usize) -> Vec<SearchHit> {
        let mut hits: Vec<SearchHit> = self
            .entries
            .iter()
            .map(|entry| {
                let bonus = usage.bonus(&entry.item.id, now);
                SearchHit {
                    item: entry.item.clone(),
                    base_score: 0,
                    frecency_bonus: bonus,
                    score: bonus,
                    match_type: MatchType::Empty,
                    matched_field: entry.primary_field,
                    ranges: Vec::new(),
                }
            })
            .collect();
        Self::sort_and_truncate(&mut hits, limit);
        hits
    }

    fn sort_and_truncate(hits: &mut Vec<SearchHit>, limit: usize) {
        hits.sort_by(|a, b| {
            ranker::compare_scores(
                a.score,
                a.base_score,
                a.matched_name(),
                b.score,
                b.base_score,
                b.matched_name(),
            )
            .then_with(|| a.item.id.cmp(&b.item.id))
        });
        hits.truncate(limit);
    }
}
