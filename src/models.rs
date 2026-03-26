use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::util::new_id;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveFile {
    pub id: String,
    pub game_name: String,
    pub path: PathBuf,
}

impl SaveFile {
    pub fn new(path: PathBuf) -> Self {
        let id = new_id();
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Unknown");

        let parent_name = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str());

        let game_name = if let Some(p) = parent_name {
            format!("{}/{}", p, file_name)
        } else {
            file_name.to_string()
        };

        Self {
            id,
            game_name,
            path,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Backup {
    pub id: String,
    pub save_file_id: String,
    pub backup_path: PathBuf,
    pub created_at: String,
    pub note: Option<String>,
}

impl Backup {
    pub fn display_time(&self) -> String {
        chrono::DateTime::parse_from_rfc3339(&self.created_at)
            .map(|dt| dt.format("%Y-%m-%d  %H:%M:%S").to_string())
            .unwrap_or_else(|_| self.created_at.clone())
    }

    pub fn original_name(&self) -> String {
        let file_name = self
            .backup_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown");

        // Strip the leading save_file_id + timestamp prefix to show only the original name.
        // Format: {save_file_id}_{YYYY-MM-DD}_{HHmmSS}_{original_name}
        file_name
            .splitn(4, '_')
            .nth(3)
            .unwrap_or(file_name)
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn temp_dir() -> TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn test_save_file_new() {
        let temp = temp_dir();
        let path = temp.path().join("test_save.dat");
        fs::write(&path, "test data").unwrap();

        let save_file = SaveFile::new(path.clone());

        assert_eq!(
            save_file.game_name,
            format!(
                "{}/test_save.dat",
                temp.path().file_name().unwrap().to_str().unwrap()
            )
        );
        assert_eq!(save_file.path, path);
        assert!(!save_file.id.is_empty());
    }

    #[test]
    fn test_save_file_new_with_unknown_name() {
        let path = PathBuf::from("/");
        let save_file = SaveFile::new(path);
        assert_eq!(save_file.game_name, "Unknown");
    }
}
