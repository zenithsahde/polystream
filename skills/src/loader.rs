use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use poly_stream_common::error::{PolyStreamError, Result};

use crate::registry::{SkillAction, SkillDefinition, SkillParameter};

#[derive(Debug, Clone)]
pub struct SkillLoader {
    base_dir: PathBuf,
}

impl Default for SkillLoader {
    fn default() -> Self {
        Self::new(default_skill_dir())
    }
}

impl SkillLoader {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn ensure_dir(&self) -> Result<()> {
        fs::create_dir_all(&self.base_dir).map_err(|err| {
            PolyStreamError::Skill(format!(
                "failed to create skill directory `{}`: {err}",
                self.base_dir.display()
            ))
        })
    }

    pub fn scan_dir(&self) -> Result<Vec<(SkillDefinition, PathBuf)>> {
        self.ensure_dir()?;

        let mut loaded = Vec::new();
        let entries = fs::read_dir(&self.base_dir).map_err(|err| {
            PolyStreamError::Skill(format!(
                "failed to read skill directory `{}`: {err}",
                self.base_dir.display()
            ))
        })?;

        for entry in entries {
            let entry = entry.map_err(|err| {
                PolyStreamError::Skill(format!(
                    "failed to read skill directory entry in `{}`: {err}",
                    self.base_dir.display()
                ))
            })?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }

            let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
                continue;
            };
            if !matches!(ext, "yaml" | "yml" | "json") {
                continue;
            }

            let definition = self.load_file(&path)?;
            loaded.push((definition, path));
        }

        Ok(loaded)
    }

    pub fn load_file(&self, path: &Path) -> Result<SkillDefinition> {
        let content = fs::read_to_string(path).map_err(|err| {
            PolyStreamError::Skill(format!(
                "failed to read skill file `{}`: {err}",
                path.display()
            ))
        })?;

        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        match ext {
            "yaml" | "yml" => parse_yaml_skill(&content),
            "json" => serde_json::from_str::<SkillDefinition>(&content).map_err(|err| {
                PolyStreamError::Skill(format!(
                    "failed to parse json skill file `{}`: {err}",
                    path.display()
                ))
            }),
            _ => Err(PolyStreamError::Validation(format!(
                "unsupported skill file extension for `{}`",
                path.display()
            ))),
        }
    }

    pub fn save_yaml(&self, definition: &SkillDefinition) -> Result<PathBuf> {
        self.ensure_dir()?;

        let file_name = format!("{}.yaml", definition.name);
        let path = self.base_dir.join(file_name);
        let content = render_yaml_skill(definition);

        fs::write(&path, content).map_err(|err| {
            PolyStreamError::Skill(format!(
                "failed to write skill file `{}`: {err}",
                path.display()
            ))
        })?;

        Ok(path)
    }

    pub fn remove_by_name(&self, name: &str) -> Result<Option<PathBuf>> {
        self.ensure_dir()?;

        let candidates = [
            self.base_dir.join(format!("{name}.yaml")),
            self.base_dir.join(format!("{name}.yml")),
            self.base_dir.join(format!("{name}.json")),
        ];

        for path in candidates {
            if path.exists() {
                fs::remove_file(&path).map_err(|err| {
                    PolyStreamError::Skill(format!(
                        "failed to remove skill file `{}`: {err}",
                        path.display()
                    ))
                })?;
                return Ok(Some(path));
            }
        }

        Ok(None)
    }
}

fn parse_yaml_skill(content: &str) -> Result<SkillDefinition> {
    let mut def = SkillDefinition {
        name: String::new(),
        description: String::new(),
        version: String::new(),
        author: None,
        triggers: Vec::new(),
        parameters: BTreeMap::new(),
        actions: BTreeMap::new(),
    };

    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let raw = lines[i];
        let line = raw.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            i += 1;
            continue;
        }

        if line.trim() == "triggers:" {
            i += 1;
            while i < lines.len() {
                let l = lines[i];
                if indentation(l) < 2 {
                    break;
                }
                let t = l.trim();
                if let Some(item) = t.strip_prefix("- ") {
                    def.triggers.push(unquote(item.trim()));
                }
                i += 1;
            }
            continue;
        }

        if line.trim() == "parameters:" {
            i += 1;
            while i < lines.len() {
                let l = lines[i];
                if indentation(l) < 2 {
                    break;
                }
                if indentation(l) != 2 || !l.trim_end().ends_with(':') {
                    i += 1;
                    continue;
                }

                let key = l.trim().trim_end_matches(':').to_string();
                let mut param = SkillParameter {
                    parameter_type: "string".to_string(),
                    required: false,
                    default: None,
                    description: None,
                };

                i += 1;
                while i < lines.len() {
                    let pl = lines[i];
                    if indentation(pl) < 4 {
                        break;
                    }
                    if let Some((pk, pv)) = parse_scalar_line(pl.trim()) {
                        match pk {
                            "type" => param.parameter_type = pv,
                            "required" => param.required = parse_bool(&pv),
                            "default" => param.default = Some(pv),
                            "description" => param.description = Some(pv),
                            _ => {}
                        }
                    }
                    i += 1;
                }

                def.parameters.insert(key, param);
            }
            continue;
        }

        if line.trim() == "actions:" {
            i += 1;
            while i < lines.len() {
                let l = lines[i];
                if indentation(l) < 2 {
                    break;
                }
                if indentation(l) != 2 || !l.trim_end().ends_with(':') {
                    i += 1;
                    continue;
                }

                let action_name = l.trim().trim_end_matches(':').to_string();
                let mut action = SkillAction {
                    description: None,
                    params: Vec::new(),
                };

                i += 1;
                while i < lines.len() {
                    let al = lines[i];
                    if indentation(al) < 4 {
                        break;
                    }

                    if al.trim() == "params:" {
                        i += 1;
                        while i < lines.len() {
                            let pl = lines[i];
                            if indentation(pl) < 6 {
                                break;
                            }
                            if let Some(item) = pl.trim().strip_prefix("- ") {
                                action.params.push(unquote(item.trim()));
                            }
                            i += 1;
                        }
                        continue;
                    }

                    if let Some((ak, av)) = parse_scalar_line(al.trim()) {
                        if ak == "description" {
                            action.description = Some(av);
                        }
                    }
                    i += 1;
                }

                def.actions.insert(action_name, action);
            }
            continue;
        }

        if let Some((k, v)) = parse_scalar_line(line) {
            match k {
                "name" => def.name = v,
                "description" => def.description = v,
                "version" => def.version = v,
                "author" => def.author = Some(v),
                _ => {}
            }
            i += 1;
            continue;
        }

        i += 1;
    }

    if def.name.is_empty() || def.description.is_empty() || def.version.is_empty() {
        return Err(PolyStreamError::Validation(
            "invalid skill yaml: name/description/version are required".to_string(),
        ));
    }

    Ok(def)
}

fn render_yaml_skill(definition: &SkillDefinition) -> String {
    let mut out = String::new();

    out.push_str(&format!("name: {}\n", quote_if_needed(&definition.name)));
    out.push_str(&format!(
        "description: {}\n",
        quote_if_needed(&definition.description)
    ));
    out.push_str(&format!(
        "version: {}\n",
        quote_if_needed(&definition.version)
    ));
    if let Some(author) = &definition.author {
        out.push_str(&format!("author: {}\n", quote_if_needed(author)));
    }

    out.push_str("\ntriggers:\n");
    for trigger in &definition.triggers {
        out.push_str(&format!("  - {}\n", quote_if_needed(trigger)));
    }

    out.push_str("\nparameters:\n");
    for (name, param) in &definition.parameters {
        out.push_str(&format!("  {}:\n", name));
        out.push_str(&format!(
            "    type: {}\n",
            quote_if_needed(&param.parameter_type)
        ));
        out.push_str(&format!("    required: {}\n", param.required));
        if let Some(default_value) = &param.default {
            out.push_str(&format!(
                "    default: {}\n",
                quote_if_needed(default_value)
            ));
        }
        if let Some(description) = &param.description {
            out.push_str(&format!(
                "    description: {}\n",
                quote_if_needed(description)
            ));
        }
    }

    out.push_str("\nactions:\n");
    for (name, action) in &definition.actions {
        out.push_str(&format!("  {}:\n", name));
        if let Some(description) = &action.description {
            out.push_str(&format!(
                "    description: {}\n",
                quote_if_needed(description)
            ));
        }
        out.push_str("    params:\n");
        for param in &action.params {
            out.push_str(&format!("      - {}\n", quote_if_needed(param)));
        }
    }

    out
}

fn parse_scalar_line(line: &str) -> Option<(&str, String)> {
    let (key, value) = line.split_once(':')?;
    Some((key.trim(), unquote(value.trim())))
}

fn parse_bool(value: &str) -> bool {
    matches!(value, "true" | "True" | "TRUE" | "1" | "yes" | "Yes")
}

fn indentation(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ').count()
}

fn unquote(value: &str) -> String {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
    {
        return trimmed[1..trimmed.len() - 1].to_string();
    }
    trimmed.to_string()
}

fn quote_if_needed(value: &str) -> String {
    if value
        .chars()
        .any(|c| c.is_whitespace() || c == ':' || c == '#')
    {
        format!("\"{}\"", value.replace('"', "\\\""))
    } else {
        value.to_string()
    }
}

pub fn default_skill_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("poly-stream")
            .join("skills");
    }

    PathBuf::from(".poly-stream/skills")
}
