//! 拼音引擎：词组词典 + 多音字多读音变体。
//!
//! 设计见 `docs/architecture.md` §6：
//! 1. 把名称切分为汉字段与非汉字段（ASCII 字母数字连续段、其余符号忽略）；
//! 2. 汉字段用内置词组词典做**最长匹配**得到首选读音，未命中处使用 `pinyin` crate
//!    的单字默认读音；
//! 3. 对每个含多读音选项的汉字位置枚举替换，生成最多 [`MAX_VARIANTS`] 个读音变体，
//!    使"重庆"同时拥有 `chongqing/cq` 与 `zhongqing/zq`；
//! 4. 每个变体携带 `full_map` / `initials_map`，记录拼音字符到原名称字符下标的映射，
//!    供匹配器生成高亮区间。

use pinyin::ToPinyinMulti;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// 每个名称最多生成的读音变体数量，避免多音字组合爆炸。
pub const MAX_VARIANTS: usize = 8;

/// 词组词典采用最长匹配，词条最大长度（与内置词典数据一致）。
const MAX_PHRASE_LEN: usize = 10;

/// 内置短语词典（由 `scripts/import-phrases.mjs` 从 phrase-pinyin-data 生成）。
static PHRASE_DATA: &str = include_str!("../data/phrases.txt");

fn phrase_dict() -> &'static HashMap<&'static str, &'static str> {
    static DICT: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    DICT.get_or_init(|| {
        let mut map: HashMap<&'static str, &'static str> = HashMap::with_capacity(52_000);
        for line in PHRASE_DATA.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((phrase, pinyin)) = line.split_once('\t') {
                // 同一词语保留首次出现的读音作为首选
                map.entry(phrase).or_insert(pinyin);
            }
        }
        map
    })
}

/// 一个读音变体：全拼串、首字母串，以及到原名称 `char` 下标的逐字符映射。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PronunciationVariant {
    /// 全拼串（无空格、小写、`ü` 写作 `v`、仅含 ASCII 字母数字）。
    pub full: String,
    /// 首字母串（中文取各字首字母，英文/数字连续段整体保留，小写）。
    pub initials: String,
    /// `full` 中每个字符对应的原名称 `char` 下标。
    #[serde(skip)]
    pub full_map: Vec<usize>,
    /// `initials` 中每个字符对应的原名称 `char` 下标。
    #[serde(skip)]
    pub initials_map: Vec<usize>,
}

/// 拼音引擎（无内部可变状态，词组词典全局惰性加载一次）。
#[derive(Debug, Clone, Copy, Default)]
pub struct PinyinEngine;

impl PinyinEngine {
    /// 创建引擎并确保词组词典已加载。
    pub fn new() -> Self {
        let _ = phrase_dict();
        Self
    }

    /// 生成名称的全部读音变体，第一个为主读音（词组优先）。
    ///
    /// 名称中没有任何可转为拼音或字母数字的内容时返回空 `Vec`。
    pub fn variants(&self, name: &str) -> Vec<PronunciationVariant> {
        let dict = phrase_dict();
        let segments = build_segments(name, dict);
        if segments.is_empty() {
            return Vec::new();
        }

        // 仅 options.len() > 1 的汉字段参与变体枚举
        let poly_segments: Vec<usize> = segments
            .iter()
            .enumerate()
            .filter_map(|(idx, seg)| match seg {
                Segment::Han { options, .. } if options.len() > 1 => Some(idx),
                _ => None,
            })
            .collect();

        let mut choices = vec![0usize; segments.len()];
        let mut variants: Vec<PronunciationVariant> = Vec::new();
        let mut seen_full: HashSet<String> = HashSet::new();

        loop {
            if let Some(variant) = assemble(&segments, &choices) {
                if seen_full.insert(variant.full.clone()) {
                    variants.push(variant);
                }
            }
            if variants.len() >= MAX_VARIANTS || poly_segments.is_empty() {
                break;
            }
            // 多进制里程表：优先枚举单个位置的异读，再枚举组合
            let mut advanced = false;
            for &seg_idx in &poly_segments {
                let max = match &segments[seg_idx] {
                    Segment::Han { options, .. } => options.len(),
                    _ => 1,
                };
                choices[seg_idx] += 1;
                if choices[seg_idx] < max {
                    advanced = true;
                    break;
                }
                choices[seg_idx] = 0;
            }
            if !advanced {
                break;
            }
        }
        variants
    }

    /// 主读音（词组优先）；无可读音内容时返回 `None`。
    pub fn primary(&self, name: &str) -> Option<PronunciationVariant> {
        self.variants(name).into_iter().next()
    }
}

/// 名称切分后的片段。
enum Segment {
    /// 单个汉字及其全部候选读音（首个为词组/默认首选）。
    Han {
        orig: usize,
        options: Vec<&'static str>,
    },
    /// ASCII 字母数字连续段（小写），原样进入全拼与首字母串。
    Literal { text: String, origs: Vec<usize> },
}

fn syllable_eq(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    fn norm(s: &str) -> String {
        s.chars().map(|c| if c == 'ü' { 'v' } else { c }).collect()
    }
    norm(a) == norm(b)
}

/// 单个汉字的候选读音：词组给出的首选读音（如有）加上 `pinyin` crate 的其余异读。
fn char_options(ch: char, phrase: Option<&'static str>) -> Vec<&'static str> {
    let mut options: Vec<&'static str> = Vec::with_capacity(4);
    if let Some(syl) = phrase {
        options.push(syl);
    }
    if let Some(multi) = ch.to_pinyin_multi() {
        for p in multi {
            let syl = p.plain();
            if !options.iter().any(|existing| syllable_eq(existing, syl)) {
                options.push(syl);
            }
        }
    }
    options
}

fn build_segments(name: &str, dict: &HashMap<&'static str, &'static str>) -> Vec<Segment> {
    let chars: Vec<(usize, char)> = name.chars().enumerate().collect();
    let mut segments = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let (_, ch) = chars[i];
        if ch.to_pinyin_multi().is_some() {
            // 找出一整段连续的汉字段
            let mut han_end = i;
            while han_end < chars.len() && chars[han_end].1.to_pinyin_multi().is_some() {
                han_end += 1;
            }

            let mut k = i;
            while k < han_end {
                let remaining = han_end - k;
                let max_len = remaining.min(MAX_PHRASE_LEN);
                let mut matched = false;

                for len in (2..=max_len).rev() {
                    let phrase: String = chars[k..k + len].iter().map(|(_, c)| *c).collect();
                    if let Some(entry) = dict.get(phrase.as_str()) {
                        let pinyin: &'static str = entry;
                        let syllables: Vec<&'static str> = pinyin.split_whitespace().collect();
                        if syllables.len() == len {
                            for (offset, syl) in syllables.into_iter().enumerate() {
                                let (orig, c) = chars[k + offset];
                                segments.push(Segment::Han {
                                    orig,
                                    options: char_options(c, Some(syl)),
                                });
                            }
                            k += len;
                            matched = true;
                            break;
                        }
                    }
                }

                if !matched {
                    let (orig, c) = chars[k];
                    segments.push(Segment::Han {
                        orig,
                        options: char_options(c, None),
                    });
                    k += 1;
                }
            }
            i = han_end;
        } else if ch.is_ascii_alphanumeric() {
            let mut text = String::new();
            let mut origs = Vec::new();
            let mut j = i;
            while j < chars.len() && chars[j].1.is_ascii_alphanumeric() {
                let (orig, c) = chars[j];
                text.push(c.to_ascii_lowercase());
                origs.push(orig);
                j += 1;
            }
            segments.push(Segment::Literal { text, origs });
            i = j;
        } else {
            // 空白、标点、符号不参与拼音串
            i += 1;
        }
    }

    segments
}

fn assemble(segments: &[Segment], choices: &[usize]) -> Option<PronunciationVariant> {
    let mut full = String::new();
    let mut initials = String::new();
    let mut full_map = Vec::new();
    let mut initials_map = Vec::new();

    for (seg_idx, seg) in segments.iter().enumerate() {
        match seg {
            Segment::Literal { text, origs } => {
                full.push_str(text);
                initials.push_str(text);
                full_map.extend_from_slice(origs);
                initials_map.extend_from_slice(origs);
            }
            Segment::Han { orig, options } => {
                let choice = choices[seg_idx].min(options.len().saturating_sub(1));
                let syl = options.get(choice).copied().unwrap_or("");
                if let Some(first) = syl.chars().next() {
                    initials.push(if first == 'ü' { 'v' } else { first });
                    initials_map.push(*orig);
                }
                for c in syl.chars() {
                    full.push(if c == 'ü' { 'v' } else { c });
                    full_map.push(*orig);
                }
            }
        }
    }

    if full.is_empty() {
        return None;
    }
    debug_assert_eq!(full.chars().count(), full_map.len());
    debug_assert_eq!(initials.chars().count(), initials_map.len());
    Some(PronunciationVariant {
        full,
        initials,
        full_map,
        initials_map,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_variant(engine: &PinyinEngine, name: &str, full: &str, initials: &str) -> bool {
        engine
            .variants(name)
            .iter()
            .any(|v| v.full == full && v.initials == initials)
    }

    #[test]
    fn netease_cloud_music() {
        let engine = PinyinEngine::new();
        let v = engine.primary("网易云音乐").unwrap();
        assert_eq!(v.full, "wangyiyunyinyue");
        // 五个字：网 w 易 y 云 y 音 y 乐 y（用户输入 wyyy 或 wyyyy 都是首字母前缀）
        assert_eq!(v.initials, "wyyyy");
    }

    #[test]
    fn chongqing_has_both_readings() {
        let engine = PinyinEngine::new();
        let primary = engine.primary("重庆").unwrap();
        assert_eq!(primary.full, "chongqing");
        assert_eq!(primary.initials, "cq");
        assert!(has_variant(&engine, "重庆", "zhongqing", "zq"));
    }

    #[test]
    fn bank_has_both_readings() {
        let engine = PinyinEngine::new();
        let primary = engine.primary("银行").unwrap();
        assert_eq!(primary.full, "yinhang");
        assert_eq!(primary.initials, "yh");
        assert!(has_variant(&engine, "银行", "yinxing", "yx"));
    }

    #[test]
    fn great_wall_has_both_readings() {
        let engine = PinyinEngine::new();
        let primary = engine.primary("长城").unwrap();
        assert_eq!(primary.full, "changcheng");
        assert_eq!(primary.initials, "cc");
        assert!(has_variant(&engine, "长城", "zhangcheng", "zc"));
    }

    #[test]
    fn music_has_both_readings() {
        let engine = PinyinEngine::new();
        let primary = engine.primary("音乐").unwrap();
        assert_eq!(primary.full, "yinyue");
        assert_eq!(primary.initials, "yy");
        assert!(has_variant(&engine, "音乐", "yinle", "yl"));
    }

    #[test]
    fn mixed_ascii_and_chinese() {
        let engine = PinyinEngine::new();
        let v = engine.primary("QQ音乐").unwrap();
        assert_eq!(v.full, "qqyinyue");
        assert_eq!(v.initials, "qqyy");
        assert_eq!(v.initials_map, vec![0, 1, 2, 3]);
        assert_eq!(v.full_map.len(), "qqyinyue".len());
    }

    #[test]
    fn char_maps_point_to_original_chars() {
        let engine = PinyinEngine::new();
        let v = engine.primary("网易云音乐").unwrap();
        // 首字母每个字一个字符，映射到原名称 0..4
        assert_eq!(v.initials_map, vec![0, 1, 2, 3, 4]);
        // 全拼：wang(0) yi(1) yun(2) yin(3) yue(4)
        assert_eq!(v.full_map.first().copied(), Some(0));
        assert_eq!(v.full_map.last().copied(), Some(4));
        assert_eq!(v.full_map.len(), 15);
    }

    #[test]
    fn variant_count_is_capped() {
        let engine = PinyinEngine::new();
        let variants = engine.variants("长长长长长");
        assert!(!variants.is_empty());
        assert!(variants.len() <= MAX_VARIANTS);
        // 去重后 full 互不相同
        let mut fulls: Vec<&str> = variants.iter().map(|v| v.full.as_str()).collect();
        fulls.sort_unstable();
        fulls.dedup();
        assert_eq!(fulls.len(), variants.len());
    }

    #[test]
    fn english_and_symbols() {
        let engine = PinyinEngine::new();
        let v = engine.primary("Visual Studio Code").unwrap();
        assert_eq!(v.full, "visualstudiocode");
        let v2 = engine.primary("7-Zip").unwrap();
        assert_eq!(v2.full, "7zip");
        assert_eq!(v2.initials, "7zip");
        assert!(engine.variants("!!! ---").is_empty());
        assert!(engine.variants("").is_empty());
    }

    #[test]
    fn pure_chinese_name_with_spaces_and_punctuation() {
        let engine = PinyinEngine::new();
        let v = engine.primary("微信 WeChat").unwrap();
        assert_eq!(v.full, "weixinwechat");
        assert_eq!(v.initials, "wxwechat");
    }
}
