//! Frecency：启动次数 + 最近使用时间的指数衰减模型。
//!
//! 公式见 `docs/architecture.md` §8：
//!
//! ```text
//! age_days = max(0, now - last_used) / 86400
//! decayed  = count * 0.5 ^ (age_days / HALF_LIFE_DAYS)
//! bonus    = MAX_BONUS * decayed / (decayed + BONUS_K)
//! ```
//!
//! 衰减在读取时按当前时间实时计算，不依赖定时任务。

use crate::model::UsageStats;

/// 衰减半衰期（天）。
pub const HALF_LIFE_DAYS: f64 = 30.0;
/// frecency 加成的上限。
pub const MAX_BONUS: f64 = 300.0;
/// 饱和系数：decayed = K 时加成达到上限的一半。
pub const BONUS_K: f64 = 3.0;
const SECONDS_PER_DAY: f64 = 86_400.0;

/// 计算某条统计在 `now` 时刻的衰减分。
pub fn decayed_score(count: u32, last_used: i64, now: i64) -> f64 {
    if count == 0 {
        return 0.0;
    }
    let age_secs = (now.saturating_sub(last_used)).max(0) as f64;
    let age_days = age_secs / SECONDS_PER_DAY;
    count as f64 * 0.5_f64.powf(age_days / HALF_LIFE_DAYS)
}

/// 由衰减分计算加成，范围 `[0, MAX_BONUS)`。
pub fn bonus_from_decayed(decayed: f64) -> f64 {
    if decayed.is_nan() || decayed <= 0.0 {
        return 0.0;
    }
    MAX_BONUS * decayed / (decayed + BONUS_K)
}

impl UsageStats {
    /// 条目在 `now` 时刻的衰减分；无记录为 0。
    pub fn decayed(&self, item_id: &str, now: i64) -> f64 {
        self.items
            .get(item_id)
            .map(|entry| decayed_score(entry.count, entry.last_used, now))
            .unwrap_or(0.0)
    }

    /// 条目在 `now` 时刻的 frecency 加成；无记录为 0。
    pub fn bonus(&self, item_id: &str, now: i64) -> f64 {
        bonus_from_decayed(self.decayed(item_id, now))
    }

    /// 记录一次成功启动并返回此刻的加成。
    pub fn record_launch(&mut self, item_id: &str, now: i64) -> f64 {
        let entry = self.items.entry(item_id.to_owned()).or_default();
        entry.count = entry.count.saturating_add(1);
        entry.last_used = now;
        let decayed = decayed_score(entry.count, entry.last_used, now);
        entry.score = decayed;
        bonus_from_decayed(decayed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;
    const T0: i64 = 1_800_000_000;

    fn approx(a: f64, b: f64, eps: f64) {
        assert!((a - b).abs() <= eps, "expected {b}, got {a}");
    }

    #[test]
    fn documented_examples() {
        // 启动 1 次 ≈ 75 分；3 次 ≈ 150；10 次 ≈ 231
        approx(bonus_from_decayed(decayed_score(1, T0, T0)), 75.0, 1e-6);
        approx(bonus_from_decayed(decayed_score(3, T0, T0)), 150.0, 1e-6);
        approx(bonus_from_decayed(decayed_score(10, T0, T0)), 230.769, 1e-3);
    }

    #[test]
    fn bonus_never_reaches_max() {
        assert!(bonus_from_decayed(1e9) < MAX_BONUS);
        assert_eq!(bonus_from_decayed(0.0), 0.0);
        assert_eq!(bonus_from_decayed(-1.0), 0.0);
    }

    #[test]
    fn half_life_halves_the_decayed_score() {
        let fresh = decayed_score(4, T0, T0);
        let later = decayed_score(4, T0, T0 + 30 * DAY);
        approx(later, fresh / 2.0, 1e-9);
        let much_later = decayed_score(4, T0, T0 + 60 * DAY);
        approx(much_later, fresh / 4.0, 1e-9);
    }

    #[test]
    fn bonus_decays_monotonically_over_time() {
        let times = [0, 1, 7, 30, 90, 365];
        let mut prev = f64::INFINITY;
        for days in times {
            let bonus = bonus_from_decayed(decayed_score(5, T0, T0 + days * DAY));
            assert!(bonus < prev, "bonus should decrease at day {days}");
            prev = bonus;
        }
    }

    #[test]
    fn clock_skew_is_clamped_to_zero_age() {
        let future = decayed_score(2, T0 + 10 * DAY, T0);
        approx(future, 2.0, 1e-9);
    }

    #[test]
    fn record_launch_accumulates() {
        let mut usage = UsageStats::default();
        assert_eq!(usage.bonus("a", T0), 0.0);
        let b1 = usage.record_launch("a", T0);
        approx(b1, 75.0, 1e-6);
        let b2 = usage.record_launch("a", T0 + 1);
        assert!(b2 > b1);
        let entry = usage.items.get("a").unwrap();
        assert_eq!(entry.count, 2);
        assert_eq!(entry.last_used, T0 + 1);
        assert!((entry.score - 2.0).abs() < 1e-9);
        // 另一个条目不受影响
        assert_eq!(usage.bonus("b", T0 + 1), 0.0);
    }

    #[test]
    fn more_launches_rank_higher_than_fewer() {
        let mut usage = UsageStats::default();
        for i in 0..10 {
            usage.record_launch("hot", T0 + i);
        }
        usage.record_launch("cold", T0);
        let now = T0 + 20;
        assert!(usage.bonus("hot", now) > usage.bonus("cold", now));
    }
}
