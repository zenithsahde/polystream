use std::collections::BTreeMap;

use poly_stream_common::error::{PolyStreamError, Result};
use serde_json::json;

use crate::registry::{SkillAction, SkillDefinition, SkillExecutionResult, SkillParameter};

pub fn definition() -> SkillDefinition {
    let mut parameters = BTreeMap::new();
    parameters.insert(
        "format".to_string(),
        SkillParameter {
            parameter_type: "string".to_string(),
            required: false,
            default: Some("csv".to_string()),
            description: Some("导出格式".to_string()),
        },
    );
    parameters.insert(
        "output".to_string(),
        SkillParameter {
            parameter_type: "string".to_string(),
            required: false,
            default: Some("./exports".to_string()),
            description: Some("输出目录".to_string()),
        },
    );

    let mut actions = BTreeMap::new();
    actions.insert(
        "export".to_string(),
        SkillAction {
            description: Some("导出采集数据".to_string()),
            params: vec!["format".to_string(), "output".to_string()],
        },
    );

    SkillDefinition {
        name: "data-export".to_string(),
        description: "数据导出工具".to_string(),
        version: "1.0.0".to_string(),
        author: Some("PolyStream Team".to_string()),
        triggers: vec!["/export-data".to_string(), "/de".to_string()],
        parameters,
        actions,
    }
}

pub fn execute(action: &str, params: &BTreeMap<String, String>) -> Result<SkillExecutionResult> {
    let format = params
        .get("format")
        .cloned()
        .unwrap_or_else(|| "csv".to_string());
    let output = params
        .get("output")
        .cloned()
        .unwrap_or_else(|| "./exports".to_string());

    match action {
        "export" => Ok(SkillExecutionResult {
            skill: "data-export".to_string(),
            action: action.to_string(),
            summary: format!("Export request accepted (format={format}, output={output})"),
            output: json!({
                "format": format,
                "output": output,
                "status": "queued"
            }),
        }),
        _ => Err(PolyStreamError::Validation(format!(
            "unknown action `{action}` for skill `data-export`"
        ))),
    }
}
