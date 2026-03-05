use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use poly_stream_common::error::{PolyStreamError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillDefinition {
    pub name: String,
    pub description: String,
    pub version: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub parameters: BTreeMap<String, SkillParameter>,
    #[serde(default)]
    pub actions: BTreeMap<String, SkillAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillParameter {
    #[serde(rename = "type")]
    pub parameter_type: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillAction {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub params: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub enum SkillSource {
    Builtin,
    File(PathBuf),
}

#[derive(Debug, Clone, Serialize)]
pub struct RegisteredSkill {
    pub definition: SkillDefinition,
    pub source: SkillSource,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillExecutionResult {
    pub skill: String,
    pub action: String,
    pub summary: String,
    pub output: serde_json::Value,
}

#[derive(Debug, Default)]
pub struct SkillRegistry {
    skills: HashMap<String, RegisteredSkill>,
}

impl SkillRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_builtin(&mut self, definition: SkillDefinition) -> Result<()> {
        self.register(definition, SkillSource::Builtin)
    }

    pub fn register_from_file(&mut self, definition: SkillDefinition, path: PathBuf) -> Result<()> {
        self.register(definition, SkillSource::File(path))
    }

    fn register(&mut self, definition: SkillDefinition, source: SkillSource) -> Result<()> {
        if definition.name.trim().is_empty() {
            return Err(PolyStreamError::Validation(
                "skill name must not be empty".to_string(),
            ));
        }
        if definition.actions.is_empty() {
            return Err(PolyStreamError::Validation(format!(
                "skill `{}` must define at least one action",
                definition.name
            )));
        }

        let name = definition.name.clone();
        self.skills
            .insert(name, RegisteredSkill { definition, source });
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&RegisteredSkill> {
        self.skills.get(name)
    }

    pub fn list(&self) -> Vec<&RegisteredSkill> {
        let mut skills: Vec<&RegisteredSkill> = self.skills.values().collect();
        skills.sort_by(|a, b| a.definition.name.cmp(&b.definition.name));
        skills
    }

    pub fn find_by_trigger(&self, trigger: &str) -> Option<&RegisteredSkill> {
        self.skills
            .values()
            .find(|skill| skill.definition.triggers.iter().any(|t| t == trigger))
    }
}
