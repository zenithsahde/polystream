use std::collections::BTreeMap;

use poly_stream_common::error::{PolyStreamError, Result};

use crate::registry::{SkillDefinition, SkillExecutionResult};

pub mod data_export;
pub mod market_analyzer;
pub mod trade_monitor;

pub fn builtin_definitions() -> Vec<SkillDefinition> {
    vec![
        market_analyzer::definition(),
        trade_monitor::definition(),
        data_export::definition(),
    ]
}

pub fn get_builtin_definition(name: &str) -> Option<SkillDefinition> {
    builtin_definitions()
        .into_iter()
        .find(|definition| definition.name == name)
}

pub fn execute_builtin(
    name: &str,
    action: &str,
    params: &BTreeMap<String, String>,
) -> Result<SkillExecutionResult> {
    match name {
        "market-analyzer" => market_analyzer::execute(action, params),
        "trade-monitor" => trade_monitor::execute(action, params),
        "data-export" => data_export::execute(action, params),
        _ => Err(PolyStreamError::Skill(format!(
            "builtin skill `{name}` is not implemented"
        ))),
    }
}
