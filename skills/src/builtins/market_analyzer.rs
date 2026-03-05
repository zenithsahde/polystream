use std::collections::BTreeMap;

use poly_stream_common::error::{PolyStreamError, Result};
use serde_json::json;

use crate::registry::{SkillAction, SkillDefinition, SkillExecutionResult, SkillParameter};

pub fn definition() -> SkillDefinition {
    let mut parameters = BTreeMap::new();
    parameters.insert(
        "market".to_string(),
        SkillParameter {
            parameter_type: "string".to_string(),
            required: true,
            default: None,
            description: Some("市场ID".to_string()),
        },
    );
    parameters.insert(
        "period".to_string(),
        SkillParameter {
            parameter_type: "string".to_string(),
            required: false,
            default: Some("24h".to_string()),
            description: Some("时间周期".to_string()),
        },
    );

    let mut actions = BTreeMap::new();
    actions.insert(
        "volume".to_string(),
        SkillAction {
            description: Some("分析成交量".to_string()),
            params: vec!["market".to_string(), "period".to_string()],
        },
    );
    actions.insert(
        "spread".to_string(),
        SkillAction {
            description: Some("分析价差".to_string()),
            params: vec!["market".to_string()],
        },
    );

    SkillDefinition {
        name: "market-analyzer".to_string(),
        description: "市场数据分析工具".to_string(),
        version: "1.0.0".to_string(),
        author: Some("PolyStream Team".to_string()),
        triggers: vec!["/analyze".to_string(), "/ma".to_string()],
        parameters,
        actions,
    }
}

pub fn execute(action: &str, params: &BTreeMap<String, String>) -> Result<SkillExecutionResult> {
    let market = params.get("market").cloned().unwrap_or_default();
    let period = params
        .get("period")
        .cloned()
        .unwrap_or_else(|| "24h".to_string());

    match action {
        "volume" => Ok(SkillExecutionResult {
            skill: "market-analyzer".to_string(),
            action: action.to_string(),
            summary: format!("Volume analysis completed for {market} ({period})"),
            output: json!({
                "market": market,
                "period": period,
                "volume_score": 0.82,
                "signal": "neutral"
            }),
        }),
        "spread" => Ok(SkillExecutionResult {
            skill: "market-analyzer".to_string(),
            action: action.to_string(),
            summary: format!("Spread analysis completed for {market}"),
            output: json!({
                "market": market,
                "spread_bps": 14.2,
                "liquidity": "medium"
            }),
        }),
        _ => Err(PolyStreamError::Validation(format!(
            "unknown action `{action}` for skill `market-analyzer`"
        ))),
    }
}
