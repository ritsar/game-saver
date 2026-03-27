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

    #[test]
    fn test_backup_original_name() {
        let backup = Backup {
            save_file_id: "abc123".to_string(),
            backup_path: PathBuf::from("/backups/abc123_2026-03-26_213819_save.dat"),
            created_at: "2026-03-26T21:38:19+00:00".to_string(),
            note: None,
        };
        assert_eq!(backup.original_name(), "save.dat");
    }

    #[test]
    fn test_backup_original_name_with_underscores_in_filename() {
        let backup = Backup {
            save_file_id: "abc123".to_string(),
            backup_path: PathBuf::from("/backups/abc123_2026-03-26_213819_my_save_file.dat"),
            created_at: "2026-03-26T21:38:19+00:00".to_string(),
            note: None,
        };
        // splitn(4) means everything after the 3rd underscore is kept intact.
        assert_eq!(backup.original_name(), "my_save_file.dat");
    }

    #[test]
    fn test_backup_display_time_formats_correctly() {
        let backup = Backup {
            save_file_id: "abc123".to_string(),
            backup_path: PathBuf::from("/backups/abc123_2026-03-26_213819_save.dat"),
            created_at: "2026-03-26T21:38:19+00:00".to_string(),
            note: None,
        };
        let display = backup.display_time();
        assert!(
            display.contains("2026-03-26"),
            "expected date in display: {display}"
        );
        assert!(
            display.contains("21:38:19"),
            "expected time in display: {display}"
        );
    }

    #[test]
    fn test_backup_display_time_fallback_on_invalid() {
        let backup = Backup {
            save_file_id: "abc123".to_string(),
            backup_path: PathBuf::from("/backups/abc123_bad_bad_save.dat"),
            created_at: "not-a-date".to_string(),
            note: None,
        };
        // Should fall back to the raw string rather than panicking.
        assert_eq!(backup.display_time(), "not-a-date");
    }
}
