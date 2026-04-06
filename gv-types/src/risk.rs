use serde::{Deserialize, Serialize};

/// Quantified MEV risk assessment for a transaction.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MevRiskScore {
    /// Overall risk score from 0 (safe) to 100 (critical).
    pub score: u8,
    pub level: RiskLevel,
    pub factors: Vec<RiskFactor>,
}

/// Categorized risk severity.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

impl std::fmt::Display for RiskLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        };
        f.write_str(s)
    }
}

/// A single contributing factor to the overall MEV risk score.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RiskFactor {
    pub name: String,
    pub weight: f64,
    pub value: f64,
    pub description: String,
}
