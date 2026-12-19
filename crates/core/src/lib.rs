//! # riffle-core
//!
//! Riffle 的平台无关核心引擎。本 crate 不依赖 Tauri 或 Windows API，
//! 只包含可独立单元测试的纯逻辑：
//!
//! - [`model`]：条目、来源、设置、命中结果等数据结构
//! - [`normalize`]：查询与名称规范化
//! - [`pinyin`]：词组词典 + 多音字多读音索引
//! - [`matcher`]：各类匹配方式与打分
//! - [`ranker`]：命中分 + frecency 合成排序
//! - [`frecency`]：使用统计与时间衰减
//! - [`index`]：预计算搜索索引与完整搜索入口
//!
//! 详细设计见 `docs/architecture.md` §5–§8。

pub mod frecency;
pub mod index;
pub mod matcher;
pub mod model;
pub mod normalize;
pub mod pinyin;
pub mod ranker;

pub use frecency::HALF_LIFE_DAYS;
pub use index::SearchIndex;
pub use matcher::{match_prepared, PreparedName, Query, RawMatch};
pub use model::{
    BuiltinSources, ColorMode, Item, ItemKind, ItemNames, Language, ManualSource, ManualSourceKind,
    MatchRange, MatchType, NameField, SavedPosition, Settings, Skin, UsageEntry, UsageStats,
    WindowSettings,
};
pub use pinyin::{PinyinEngine, PronunciationVariant};
pub use ranker::SearchHit;
