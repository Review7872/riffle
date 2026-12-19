//! M1 验收测试：通过公开 API 验证匹配、排序、frecency 与索引行为。
//! 对应 `docs/roadmap.md` M1 验收标准。

use riffle_core::{
    Item, ItemKind, ItemNames, MatchType, NameField, PinyinEngine, SearchIndex, UsageStats,
};
use std::time::Instant;

const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

fn item(id: &str, original: &str, zh: Option<&str>, en: Option<&str>, aliases: &[&str]) -> Item {
    Item {
        id: id.to_string(),
        kind: ItemKind::Shortcut,
        source_id: "start-menu-user".to_string(),
        target: format!("C:\\Apps\\{original}.lnk"),
        location: format!("C:\\Apps\\{original}.lnk"),
        args: None,
        working_dir: None,
        icon_key: String::new(),
        names: ItemNames {
            original: original.to_string(),
            zh: zh.map(str::to_string),
            en: en.map(str::to_string),
            aliases: aliases.iter().map(|s| s.to_string()).collect(),
        },
        enabled_default: true,
        file_size: None,
        modified: None,
    }
}

fn sample_items() -> Vec<Item> {
    vec![
        item(
            "itm_wyy",
            "网易云音乐",
            Some("网易云音乐"),
            Some("NetEase Cloud Music"),
            &[],
        ),
        // 与"网易云音乐"共享 wyy 首字母前缀的短名竞争者（3 字）
        item(
            "itm_wyy2",
            "网易云",
            Some("网易云"),
            Some("NetEase Study"),
            &[],
        ),
        item(
            "itm_vsc",
            "Visual Studio Code",
            None,
            Some("Visual Studio Code"),
            &[],
        ),
        item("itm_wx", "微信", Some("微信"), Some("WeChat"), &["wxapp"]),
        item(
            "itm_cq",
            "重庆银行",
            Some("重庆银行"),
            Some("Bank of Chongqing"),
            &[],
        ),
        item("itm_cc", "长城", Some("长城"), Some("Great Wall"), &[]),
        item("itm_music", "音乐", Some("音乐"), None, &[]),
        item(
            "itm_calc",
            "计算器",
            Some("计算器"),
            Some("Calculator"),
            &[],
        ),
    ]
}

fn sample_index() -> SearchIndex {
    SearchIndex::build(sample_items(), &PinyinEngine::new())
}

fn top_ids(index: &SearchIndex, query: &str, usage: &UsageStats, now: i64) -> Vec<String> {
    index
        .search(query, usage, now, 10)
        .into_iter()
        .map(|h| h.item.id)
        .collect()
}

#[test]
fn netease_cloud_music_all_inputs() {
    let index = sample_index();
    let usage = UsageStats::default();

    // 这些查询下"网易云音乐"都是最合理的第一名
    for (query, expected_type) in [
        ("wyyy", MatchType::Initials),
        ("wyyyy", MatchType::Initials),
        ("云音乐", MatchType::Substring),
    ] {
        let hits = index.search(query, &usage, NOW, 10);
        let top = hits
            .first()
            .unwrap_or_else(|| panic!("query {query} should hit"));
        assert_eq!(top.item.id, "itm_wyy", "query = {query}");
        assert_eq!(top.match_type, expected_type, "query = {query}");
        assert_eq!(top.matched_field, NameField::Zh, "query = {query}");

        let display: Vec<char> = top.matched_name().chars().collect();
        let highlighted: String = top
            .ranges
            .iter()
            .filter_map(|r| display.get(r.start..r.end))
            .map(|chars| chars.iter().collect::<String>())
            .collect();
        assert!(
            !highlighted.is_empty(),
            "query = {query} should highlight something"
        );
    }

    // 全拼前缀："网易云"与"网易云音乐"都命中（"wangyiyun" 同时是两者的前缀）
    let hits = index.search("wangyiyun", &usage, NOW, 10);
    let wyy = hits
        .iter()
        .find(|h| h.item.id == "itm_wyy")
        .expect("网易云音乐应命中");
    assert_eq!(wyy.match_type, MatchType::PinyinFullPrefix);
    assert_eq!(wyy.matched_field, NameField::Zh);
    assert!(hits.iter().any(|h| h.item.id == "itm_wyy2"));
}

#[test]
fn highlighted_ranges_are_correct() {
    let index = sample_index();
    let usage = UsageStats::default();

    let hit = &index.search("wyyy", &usage, NOW, 1)[0];
    assert_eq!(
        hit.ranges,
        vec![riffle_core::MatchRange { start: 0, end: 4 }]
    );

    let hit = &index.search("云音乐", &usage, NOW, 1)[0];
    assert_eq!(
        hit.ranges,
        vec![riffle_core::MatchRange { start: 2, end: 5 }]
    );

    // 英文名命中时区间相对于英文名（matched_field = En）
    let hit = &index.search("cloud", &usage, NOW, 1)[0];
    assert_eq!(hit.item.id, "itm_wyy");
    assert_eq!(hit.matched_field, NameField::En);
    assert_eq!(hit.match_type, MatchType::Substring);
    assert_eq!(
        hit.ranges,
        vec![riffle_core::MatchRange { start: 8, end: 13 }]
    );
}

#[test]
fn visual_studio_code_all_inputs() {
    let index = sample_index();
    let usage = UsageStats::default();

    for (query, expected_type) in [
        ("code", MatchType::Substring),
        ("vsc", MatchType::Initials),
        ("vscode", MatchType::Fuzzy),
        ("visual", MatchType::Prefix),
    ] {
        let hits = index.search(query, &usage, NOW, 10);
        let top = hits
            .iter()
            .find(|h| h.item.id == "itm_vsc")
            .unwrap_or_else(|| panic!("query {query} should hit Visual Studio Code"));
        let _ = top;
        let first_id = hits.first().map(|h| h.item.id.as_str()).unwrap_or("");
        assert_eq!(first_id, "itm_vsc", "query = {query} should rank it first");
        assert_eq!(top.match_type, expected_type, "query = {query}");
        assert_eq!(top.matched_field, NameField::En, "query = {query}");
    }
}

#[test]
fn polyphonic_characters_all_readings_hit() {
    let index = sample_index();
    let usage = UsageStats::default();

    // 重庆：chong qing (cq) 与 zhong qing (zq)
    for q in ["cq", "zq", "chongqing", "zhongqing"] {
        assert_eq!(top_ids(&index, q, &usage, NOW)[0], "itm_cq", "query = {q}");
    }
    // 银行：yin hang (yh) 与 yin xing (yx) —— 位于"重庆银行"后两个字
    for q in ["yh", "yx", "yinhang", "yinxing"] {
        let ids = top_ids(&index, q, &usage, NOW);
        assert_eq!(
            ids.first().map(String::as_str),
            Some("itm_cq"),
            "query = {q}"
        );
    }
    // 长城：chang cheng (cc) 与 zhang cheng (zc)
    for q in ["cc", "zc", "changcheng", "zhangcheng"] {
        assert_eq!(top_ids(&index, q, &usage, NOW)[0], "itm_cc", "query = {q}");
    }
    // 音乐：yin yue / yin le
    for q in ["yinyue", "yinle"] {
        let hits = index.search(q, &usage, NOW, 10);
        let music = hits.iter().find(|h| h.item.id == "itm_music").unwrap();
        assert_eq!(music.match_type, MatchType::PinyinFullPrefix, "query = {q}");
    }
}

#[test]
fn english_name_and_alias_matching() {
    let index = sample_index();
    let usage = UsageStats::default();

    // 英文名精确匹配
    let hits = index.search("wechat", &usage, NOW, 10);
    assert_eq!(hits[0].item.id, "itm_wx");
    assert_eq!(hits[0].match_type, MatchType::Exact);
    assert_eq!(hits[0].matched_field, NameField::En);

    // 拼音全拼前缀
    let hits = index.search("weixin", &usage, NOW, 10);
    assert_eq!(hits[0].item.id, "itm_wx");
    assert_eq!(hits[0].match_type, MatchType::PinyinFullPrefix);

    // 别名精确匹配
    let hits = index.search("wxapp", &usage, NOW, 10);
    assert_eq!(hits[0].item.id, "itm_wx");
    assert_eq!(hits[0].match_type, MatchType::Exact);
    assert_eq!(hits[0].matched_field, NameField::Alias(0));
}

#[test]
fn common_inputs_rank_classes_correctly() {
    let index = sample_index();
    let usage = UsageStats::default();

    // 名称前缀 (850) > 全拼前缀 (740) > 子串 (620) > 模糊 (<=400)
    let exact = index.search("计算器", &usage, NOW, 10);
    assert_eq!(exact[0].match_type, MatchType::Exact);
    assert_eq!(exact[0].base_score, 1000);

    let prefix = index.search("计算", &usage, NOW, 10);
    assert_eq!(prefix[0].match_type, MatchType::Prefix);
    assert_eq!(prefix[0].base_score, 850);

    // 结果按综合分降序
    let hits = index.search("wang", &usage, NOW, 10);
    for pair in hits.windows(2) {
        assert!(pair[0].score >= pair[1].score);
    }
}

#[test]
fn frecency_lifts_frequently_used_app_above_equal_match() {
    let index = sample_index();
    let mut usage = UsageStats::default();

    // 冷启动时"网易云"(3 字，首字母 wyy 精确) 与"网易云音乐"(5 字，首字母前缀) 同为 780 分，短名在前
    let cold = top_ids(&index, "wyy", &usage, NOW);
    assert_eq!(cold[0], "itm_wyy2");
    assert_eq!(cold[1], "itm_wyy");

    // 多次使用"网易云音乐"后应升至第一
    for i in 0..8 {
        usage.record_launch("itm_wyy", NOW + i);
    }
    let warm = top_ids(&index, "wyy", &usage, NOW + 10);
    assert_eq!(warm[0], "itm_wyy");

    // 命中等级相同，基础分一致，差异完全来自 frecency 加成
    let hits = index.search("wyy", &usage, NOW + 10, 10);
    let a = hits.iter().find(|h| h.item.id == "itm_wyy").unwrap();
    let b = hits.iter().find(|h| h.item.id == "itm_wyy2").unwrap();
    assert_eq!(a.base_score, b.base_score);
    assert!(a.frecency_bonus > b.frecency_bonus);
    assert!(a.score > b.score);
}

#[test]
fn frecency_bonus_decays_over_time() {
    let index = sample_index();
    let mut usage = UsageStats::default();
    for i in 0..5 {
        usage.record_launch("itm_wyy", NOW + i);
    }
    let fresh = index
        .search("wyyy", &usage, NOW + 10, 10)
        .into_iter()
        .find(|h| h.item.id == "itm_wyy")
        .unwrap();
    let later = index
        .search("wyyy", &usage, NOW + 120 * DAY, 10)
        .into_iter()
        .find(|h| h.item.id == "itm_wyy")
        .unwrap();
    assert!(later.frecency_bonus < fresh.frecency_bonus);
    assert!(later.score < fresh.score);
    assert_eq!(later.base_score, fresh.base_score);
}

#[test]
fn empty_query_lists_items_by_frecency_and_respects_limit() {
    let index = sample_index();
    let mut usage = UsageStats::default();
    for i in 0..4 {
        usage.record_launch("itm_calc", NOW + i);
    }

    let hits = index.search("   ", &usage, NOW + 10, 50);
    assert_eq!(hits.len(), sample_items().len());
    assert_eq!(hits[0].item.id, "itm_calc");
    assert_eq!(hits[0].match_type, MatchType::Empty);
    assert!(hits[0].ranges.is_empty());

    let limited = index.search("", &usage, NOW + 10, 3);
    assert_eq!(limited.len(), 3);
    assert_eq!(limited[0].item.id, "itm_calc");

    assert!(index.search("w", &usage, NOW, 0).is_empty());
}

#[test]
fn search_results_serialize_to_json() {
    let index = sample_index();
    let usage = UsageStats::default();
    let hits = index.search("wyyy", &usage, NOW, 1);
    let json = serde_json::to_value(&hits[0]).unwrap();
    assert_eq!(json["item"]["id"], "itm_wyy");
    assert_eq!(json["match_type"], "initials");
    assert_eq!(json["matched_field"], "zh");
    assert_eq!(json["ranges"][0]["start"], 0);
    assert_eq!(json["ranges"][0]["end"], 4);
    let round: riffle_core::SearchHit = serde_json::from_value(json).unwrap();
    assert_eq!(round, hits[0]);
}

#[test]
fn malformed_and_unknown_queries_are_safe() {
    let index = sample_index();
    let usage = UsageStats::default();
    assert!(index.search("zzzzzz", &usage, NOW, 10).is_empty());
    assert!(index.search("%%%", &usage, NOW, 10).is_empty());
    // 全角与大小写输入
    let hits = index.search("ＶＳＣ", &usage, NOW, 10);
    assert_eq!(hits[0].item.id, "itm_vsc");
    let hits = index.search("  W E C H A T  ", &usage, NOW, 10);
    assert!(hits.iter().any(|h| h.item.id == "itm_wx"));
}

#[test]
fn pinyin_umlaut_matches_with_v() {
    let items = vec![item("itm_lv", "绿色", Some("绿色"), None, &[])];
    let index = SearchIndex::build(items, &PinyinEngine::new());
    let usage = UsageStats::default();
    for q in ["lvse", "lv", "lüse"] {
        let hits = index.search(q, &usage, NOW, 10);
        assert_eq!(hits[0].item.id, "itm_lv", "query = {q}");
    }
}

#[test]
fn performance_1000_items() {
    let engine = PinyinEngine::new();
    let mut items = sample_items();
    let zh_words = [
        "网易云音乐",
        "腾讯会议",
        "钉钉",
        "飞书",
        "微信",
        "企业微信",
        "百度网盘",
        "阿里云盘",
        "哔哩哔哩",
        "知乎",
        "小红书",
        "抖音",
        "淘宝",
        "京东",
        "美团",
        "拼多多",
    ];
    let en_words = [
        "Visual Studio Code",
        "Google Chrome",
        "Mozilla Firefox",
        "Microsoft Edge",
        "Notepad",
        "Calculator",
        "Photoshop",
        "Blender",
        "Steam",
        "Spotify",
        "Discord",
        "Slack",
        "Figma",
        "Obsidian",
        "Postman",
        "Docker Desktop",
    ];
    for i in 0..1000 {
        let zh = zh_words[i % zh_words.len()];
        let en = en_words[(i / zh_words.len()) % en_words.len()];
        items.push(item(
            &format!("itm_perf_{i}"),
            &format!("{zh}{i}"),
            Some(&format!("{zh}{i}")),
            Some(&format!("{en} {i}")),
            &[],
        ));
    }
    let index = SearchIndex::build(items, &engine);
    assert_eq!(index.len(), 1000 + sample_items().len());

    let usage = UsageStats::default();
    let queries = [
        "wyyy",
        "wangyiyun",
        "云音乐",
        "vsc",
        "code",
        "wyx",
        "yyy",
        "wechat",
        "dingding",
        "qqhy",
    ];
    // 预热
    for q in queries {
        let _ = index.search(q, &usage, NOW, 50);
    }
    // debug 构建慢一个数量级，少量迭代快速冒烟；release 下跑完整次数
    let iterations = if cfg!(debug_assertions) { 10 } else { 200 };
    let start = Instant::now();
    let mut total_hits = 0usize;
    for _ in 0..iterations {
        for q in queries {
            total_hits += index.search(q, &usage, NOW, 50).len();
        }
    }
    let elapsed = start.elapsed();
    let calls = (iterations * queries.len()) as f64;
    let avg_us = elapsed.as_secs_f64() * 1e6 / calls;
    println!(
        "perf: {calls:.0} searches over {} items, avg {:.1} µs/search, hits={total_hits}",
        index.len(),
        avg_us
    );

    if cfg!(debug_assertions) {
        assert!(avg_us < 50_000.0, "debug search too slow: {avg_us} µs");
    } else {
        assert!(
            avg_us < 2_000.0,
            "release search slower than 2ms: {avg_us} µs"
        );
    }
}
