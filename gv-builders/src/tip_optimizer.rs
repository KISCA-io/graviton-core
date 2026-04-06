/// Calculates the optimal builder tip.
pub struct TipOptimizer;

impl TipOptimizer {
    /// Formula: `min(user_savings * 10%, median_tip, user_max)`.
    pub fn calculate_tip(user_savings_wei: u128, median_tip_wei: u128, user_max_wei: u128) -> u128 {
        let ten_percent = user_savings_wei / 10;
        ten_percent.min(median_tip_wei).min(user_max_wei)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tip_is_ten_percent_of_savings() {
        assert_eq!(TipOptimizer::calculate_tip(1000, 500, 500), 100);
    }

    #[test]
    fn tip_capped_by_median() {
        assert_eq!(TipOptimizer::calculate_tip(1000, 50, 500), 50);
    }

    #[test]
    fn tip_capped_by_user_max() {
        assert_eq!(TipOptimizer::calculate_tip(1000, 500, 30), 30);
    }

    #[test]
    fn zero_savings_gives_zero_tip() {
        assert_eq!(TipOptimizer::calculate_tip(0, 500, 500), 0);
    }
}
