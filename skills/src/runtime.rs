use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use poly_stream_common::error::{PolyStreamError, Result};

use crate::{
    builtins,
    loader::SkillLoader,
    registry::{RegisteredSkill, SkillExecutionResult, SkillRegistry, SkillSource},
};

#[derive(Debug, Clone)]
pub struct SkillSummary {
    pub name: String,
    pub version: String,
    pub description: String,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct TriggerRunResult {
    pub trigger: String,
    pub execution: SkillExecutionResult,
}

#[derive(Debug)]
pub struct SkillRuntime {
    loader: SkillLoader,
    registry: SkillRegistry,
}

impl SkillRuntime {
    pub fn initialize() -> Result<Self> {
        let loader = SkillLoader::default();
        match Self::from_loader(loader.clone()) {
            Ok(runtime) => Ok(runtime),
            Err(err) => {
                if is_permission_error(&err) {
                    let fallback = SkillLoader::new(PathBuf::from(".poly-stream/skills"));
                    Self::from_loader(fallback)
                } else {
                    Err(err)
                }
            }
        }
    }

    pub fn from_loader(loader: SkillLoader) -> Result<Self> {
        let mut registry = SkillRegistry::new();

        for definition in builtins::builtin_definitions() {
            registry.register_builtin(definition)?;
        }

        for (definition, path) in loader.scan_dir()? {
            registry.register_from_file(definition, path)?;
        }

        Ok(Self { loader, registry })
    }

    pub fn skill_dir(&self) -> &Path {
        self.loader.base_dir()
    }

    pub fn list(&self) -> Vec<SkillSummary> {
        self.registry
            .list()
            .into_iter()
            .map(|skill| SkillSummary {
                name: skill.definition.name.clone(),
                version: skill.definition.version.clone(),
                description: skill.definition.description.clone(),
                source: match skill.source {
                    SkillSource::Builtin => "builtin".to_string(),
                    SkillSource::File(_) => "installed".to_string(),
                },
            })
            .collect()
    }

    pub fn info(&self, name: &str) -> Option<&RegisteredSkill> {
        self.registry.get(name)
    }

    pub fn install(&mut self, name_or_path: &str) -> Result<String> {
        let definition = if Path::new(name_or_path).exists() {
            self.loader.load_file(Path::new(name_or_path))?
        } else {
            builtins::get_builtin_definition(name_or_path).ok_or_else(|| {
                PolyStreamError::Skill(format!(
                    "skill `{name_or_path}` not found (builtin name or file path expected)"
                ))
            })?
        };

        let path = self.loader.save_yaml(&definition)?;
        self.registry
            .register_from_file(definition.clone(), path.clone())?;

        Ok(format!(
            "installed `{}` to {}",
            definition.name,
            path.display()
        ))
    }

    pub fn uninstall(&mut self, name: &str) -> Result<String> {
        let removed = self.loader.remove_by_name(name)?;

        match removed {
            Some(path) => {
                let loader = self.loader.clone();
                *self = Self::from_loader(loader)?;
                Ok(format!("uninstalled `{name}` from {}", path.display()))
            }
            None => {
                if builtins::get_builtin_definition(name).is_some() {
                    Err(PolyStreamError::Skill(format!(
                        "`{name}` is a builtin skill and cannot be removed"
                    )))
                } else {
                    Err(PolyStreamError::Skill(format!(
                        "skill `{name}` is not installed"
                    )))
                }
            }
        }
    }

    pub fn run(
        &self,
        name: &str,
        action: &str,
        provided_params: BTreeMap<String, String>,
    ) -> Result<SkillExecutionResult> {
        let skill = self
            .registry
            .get(name)
            .ok_or_else(|| PolyStreamError::Skill(format!("skill `{name}` not found")))?;

        let action_def = skill.definition.actions.get(action).ok_or_else(|| {
            PolyStreamError::Validation(format!("action `{action}` not found in skill `{name}`"))
        })?;

        let mut resolved = provided_params.clone();
        for (param_name, param_def) in &skill.definition.parameters {
            if !resolved.contains_key(param_name) {
                if let Some(default_value) = &param_def.default {
                    resolved.insert(param_name.clone(), default_value.clone());
                }
            }
        }

        for required in &action_def.params {
            if !resolved.contains_key(required) {
                return Err(PolyStreamError::Validation(format!(
                    "missing required parameter `{required}` for `{name} {action}`"
                )));
            }
        }

        if builtins::get_builtin_definition(name).is_some() {
            return builtins::execute_builtin(name, action, &resolved);
        }

        match &skill.source {
            SkillSource::Builtin => builtins::execute_builtin(name, action, &resolved),
            SkillSource::File(path) => {
                execute_external_skill(name, action, &resolved, path)
            }
        }
    }

    pub fn run_trigger_command(&self, command_line: &str) -> Result<Option<TriggerRunResult>> {
        let tokens: Vec<&str> = command_line.split_whitespace().collect();
        if tokens.is_empty() {
            return Ok(None);
        }

        let trigger = tokens[0];
        let Some(skill) = self.registry.find_by_trigger(trigger) else {
            return Ok(None);
        };

        let mut index = 1;
        let action = if let Some(candidate) = tokens.get(index) {
            if skill.definition.actions.contains_key(*candidate) {
                index += 1;
                (*candidate).to_string()
            } else {
                first_action_name(skill)?
            }
        } else {
            first_action_name(skill)?
        };

        let action_def = skill.definition.actions.get(&action).ok_or_else(|| {
            PolyStreamError::Validation(format!("action `{action}` not found in skill"))
        })?;

        let mut params = BTreeMap::new();
        for token in tokens.iter().skip(index) {
            if let Some((k, v)) = token.split_once('=') {
                params.insert(k.to_string(), v.to_string());
            }
        }

        let positional: Vec<&str> = tokens
            .iter()
            .skip(index)
            .copied()
            .filter(|t| !t.contains('='))
            .collect();

        for (idx, param_name) in action_def.params.iter().enumerate() {
            if params.contains_key(param_name) {
                continue;
            }
            if let Some(value) = positional.get(idx) {
                params.insert(param_name.clone(), (*value).to_string());
            }
        }

        let execution = self.run(&skill.definition.name, &action, params)?;

        Ok(Some(TriggerRunResult {
            trigger: trigger.to_string(),
            execution,
        }))
    }
}

fn first_action_name(skill: &RegisteredSkill) -> Result<String> {
    skill
        .definition
        .actions
        .keys()
        .next()
        .cloned()
        .ok_or_else(|| {
            PolyStreamError::Validation(format!("skill `{}` has no actions", skill.definition.name))
        })
}

fn execute_external_skill(
    name: &str,
    action: &str,
    params: &BTreeMap<String, String>,
    skill_path: &Path,
) -> Result<SkillExecutionResult> {
    // Look for an executable script next to the skill YAML file
    let skill_dir = skill_path.parent().unwrap_or(Path::new("."));
    let script_name = format!("{name}-{action}");

    // Try common script extensions
    let candidates = [
        skill_dir.join(&script_name),
        skill_dir.join(format!("{script_name}.sh")),
        skill_dir.join(format!("{script_name}.py")),
    ];

    let script_path = candidates.iter().find(|p| p.exists());

    match script_path {
        Some(script) => {
            let mut cmd = std::process::Command::new(script);
            for (k, v) in params {
                cmd.env(format!("SKILL_PARAM_{}", k.to_uppercase()), v);
            }
            cmd.env("SKILL_NAME", name);
            cmd.env("SKILL_ACTION", action);

            let output = cmd.output().map_err(|e| {
                PolyStreamError::Skill(format!("failed to execute {}: {e}", script.display()))
            })?;

            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();

            if !output.status.success() {
                return Err(PolyStreamError::Skill(format!(
                    "skill `{name}` action `{action}` failed (exit {}): {stderr}",
                    output.status.code().unwrap_or(-1)
                )));
            }

            let output_value = serde_json::from_str(&stdout).unwrap_or_else(|_| {
                serde_json::json!({
                    "stdout": stdout.trim(),
                    "stderr": stderr.trim(),
                })
            });

            Ok(SkillExecutionResult {
                skill: name.to_string(),
                action: action.to_string(),
                summary: format!("executed external skill `{name}` action `{action}`"),
                output: output_value,
            })
        }
        None => {
            // No script found — fall back to reporting params as result
            Ok(SkillExecutionResult {
                skill: name.to_string(),
                action: action.to_string(),
                summary: format!(
                    "executed skill `{name}` action `{action}` (no script found at {})",
                    skill_dir.display()
                ),
                output: serde_json::json!({
                    "skill": name,
                    "action": action,
                    "params": params,
                    "note": "no executable script found; create one to enable external execution"
                }),
            })
        }
    }
}

fn is_permission_error(err: &PolyStreamError) -> bool {
    matches!(err, PolyStreamError::Skill(message) if message.contains("Operation not permitted") || message.contains("Permission denied"))
}
