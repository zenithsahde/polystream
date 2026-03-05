//! AI memory layer — persists conversation history and long-term notes across sessions.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::{AiMessage, AiRole};

/// Maximum conversation turns (user+assistant pairs) to keep in history file.
const MAX_HISTORY_TURNS: usize = 50;
/// Maximum conversation turns to inject into the prompt context.
const MAX_CONTEXT_TURNS: usize = 20;

/// Persistent memory store for the AI assistant.
#[derive(Debug)]
pub struct AiMemory {
    dir: PathBuf,
    pub history: Vec<MemoryMessage>,
    pub notes: Vec<MemoryNote>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryMessage {
    pub role: String,
    pub content: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryNote {
    pub key: String,
    pub value: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct HistoryFile {
    messages: Vec<MemoryMessage>,
}

#[derive(Debug, Serialize, Deserialize)]
struct NotesFile {
    notes: Vec<MemoryNote>,
}

impl AiMemory {
    /// Create a new memory instance, loading from disk if files exist.
    pub fn load() -> Self {
        let dir = memory_dir();
        let _ = fs::create_dir_all(&dir);

        let history = load_history(&dir);
        let notes = load_notes(&dir);

        Self { dir, history, notes }
    }

    /// Save current state to disk.
    pub fn save(&self) {
        let _ = fs::create_dir_all(&self.dir);
        save_history(&self.dir, &self.history);
        save_notes(&self.dir, &self.notes);
    }

    /// Add a user+assistant turn to history.
    pub fn add_turn(&mut self, user_input: &str, assistant_response: &str) {
        let ts = Utc::now().to_rfc3339();
        self.history.push(MemoryMessage {
            role: "user".to_string(),
            content: user_input.to_string(),
            timestamp: ts.clone(),
        });
        self.history.push(MemoryMessage {
            role: "assistant".to_string(),
            content: assistant_response.to_string(),
            timestamp: ts,
        });

        // Trim to max turns (each turn = 2 messages)
        let max_messages = MAX_HISTORY_TURNS * 2;
        if self.history.len() > max_messages {
            self.history.drain(..self.history.len() - max_messages);
        }
    }

    /// Set or update a note by key.
    pub fn set_note(&mut self, key: &str, value: &str) {
        let ts = Utc::now().to_rfc3339();
        if let Some(existing) = self.notes.iter_mut().find(|n| n.key == key) {
            existing.value = value.to_string();
            existing.updated_at = ts;
        } else {
            self.notes.push(MemoryNote {
                key: key.to_string(),
                value: value.to_string(),
                updated_at: ts,
            });
        }
    }

    /// Remove a note by key.
    pub fn remove_note(&mut self, key: &str) -> bool {
        let before = self.notes.len();
        self.notes.retain(|n| n.key != key);
        self.notes.len() < before
    }

    /// Get recent history as AiMessage for context injection.
    pub fn recent_context(&self) -> Vec<AiMessage> {
        let max_messages = MAX_CONTEXT_TURNS * 2;
        let start = self.history.len().saturating_sub(max_messages);
        self.history[start..]
            .iter()
            .map(|m| AiMessage {
                role: if m.role == "user" {
                    AiRole::User
                } else {
                    AiRole::Assistant
                },
                content: m.content.clone(),
            })
            .collect()
    }

    /// Build a summary of notes for system prompt injection.
    pub fn notes_context(&self) -> Option<String> {
        if self.notes.is_empty() {
            return None;
        }
        let mut ctx = String::from("## User Memory (remembered from previous sessions)\n");
        for note in &self.notes {
            ctx.push_str(&format!("- {}: {}\n", note.key, note.value));
        }
        Some(ctx)
    }

    /// Clear all conversation history (keeps notes).
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Clear everything.
    pub fn clear_all(&mut self) {
        self.history.clear();
        self.notes.clear();
    }

    /// List all notes.
    pub fn list_notes(&self) -> &[MemoryNote] {
        &self.notes
    }
}

fn memory_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("poly-stream")
        .join("ai_memory")
}

fn history_path(dir: &Path) -> PathBuf {
    dir.join("history.json")
}

fn notes_path(dir: &Path) -> PathBuf {
    dir.join("notes.json")
}

fn load_history(dir: &Path) -> Vec<MemoryMessage> {
    let path = history_path(dir);
    let Ok(content) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<HistoryFile>(&content)
        .map(|f| f.messages)
        .unwrap_or_default()
}

fn load_notes(dir: &Path) -> Vec<MemoryNote> {
    let path = notes_path(dir);
    let Ok(content) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<NotesFile>(&content)
        .map(|f| f.notes)
        .unwrap_or_default()
}

fn save_history(dir: &Path, messages: &[MemoryMessage]) {
    let file = HistoryFile {
        messages: messages.to_vec(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&file) {
        let _ = fs::write(history_path(dir), json);
    }
}

fn save_notes(dir: &Path, notes: &[MemoryNote]) {
    let file = NotesFile {
        notes: notes.to_vec(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&file) {
        let _ = fs::write(notes_path(dir), json);
    }
}
