use crate::tauri_api::PdfMetadata;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFileEntry {
    pub path: String,
    pub name: String,
    pub pages: u32,
    pub size_bytes: u64,
    pub opened_at: String,
    pub starred: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OpenTab {
    pub id: String,
    pub original_path: String,
    pub meta: PdfMetadata,
    pub undo_stack: Vec<String>,
    pub redo_stack: Vec<String>,
    pub dirty: bool,
    pub initial_tool: Option<String>,
    pub initial_tool_seq: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrganizeGridItem {
    pub id: String,
    pub source_page: u32,
    pub rotate_delta: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusKind {
    Idle,
    Ok,
    Err,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusMsg {
    pub kind: StatusKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSessionTab {
    pub original_path: String,
    pub working_path: String,
    pub file_name: String,
    pub dirty: bool,
}
