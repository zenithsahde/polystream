//! PolyStream skills module

pub const MODULE_NAME: &str = "poly-stream-skills";

pub mod builtins;
pub mod loader;
pub mod registry;
pub mod runtime;

pub use loader::{default_skill_dir, SkillLoader};
pub use registry::{
    RegisteredSkill, SkillAction, SkillDefinition, SkillExecutionResult, SkillParameter,
    SkillRegistry, SkillSource,
};
pub use runtime::{SkillRuntime, SkillSummary, TriggerRunResult};
