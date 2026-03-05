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
        "threshold".to_string(),
        SkillParameter {
            parameter_type: "number".to_string(),
            required: false,
            default: Some("1000".to_string()),
            description: Some("触发阈值".to_string()),
        },
    );

    let mut actions = BTreeMap::new();
    actions.insert(
        "watch".to_string(),
        SkillAction {
            description: Some("监控大额成交".to_string()),
            params: vec!["market".to_string(), "threshold".to_string()],
        },
    );

    SkillDefinition {
        name: "trade-monitor".to_string(),
        description: "交易监控工具".to_string(),
        version: "1.0.0".to_string(),
        author: Some("PolyStream Team".to_string()),
        triggers: vec!["/monitor".to_string(), "/tm".to_string()],
        parameters,
        actions,
    }
}

pub fn execute(action: &str, params: &BTreeMap<String, String>) -> Result<SkillExecutionResult> {
    let market = params.get("market").cloned().unwrap_or_default();
    let threshold = params
        .get("threshold")
        .cloned()
        .unwrap_or_else(|| "1000".to_string());

    match action {
        "watch" => Ok(SkillExecutionResult {
            skill: "trade-monitor".to_string(),
            action: action.to_string(),
            summary: format!("Trade monitoring active for {market} (threshold={threshold})"),
            output: json!({
                "market": market,
                "threshold": threshold,
                "status": "watching"
            }),
        }),
        _ => Err(PolyStreamError::Validation(format!(
            "unknown action `{action}` for skill `trade-monitor`"
        ))),
    }
}
