use crate::models::Backup;
use crate::util::{copy_recursive, remove_recursive};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct BackupMeta {
    note: Option<String>,
}

pub struct SaveManager {
    backup_dir: PathBuf,
}

impl SaveManager {
    pub fn new() -> Self {
        let backup_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("game-saver")
            .join("backups");
        Self::with_dir(backup_dir)
    }

    pub fn with_dir(backup_dir: PathBuf) -> Self {
        if let Err(e) = fs::create_dir_all(&backup_dir) {
            log::error!("Failed to create backup directory: {e}");
        }
        Self { backup_dir }
    }

    fn backups_path(&self) -> PathBuf {
        self.backup_dir.join("backups.json")
    }

    fn load_backup_meta(&self) -> HashMap<String, BackupMeta> {
        let path = self.backups_path();
        if path.exists() {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(meta) = serde_json::from_str(&content) {
                    return meta;
                }
            }
        }
        HashMap::new()
    }

    fn save_backup_meta(&self, meta: &HashMap<String, BackupMeta>) {
        if let Ok(content) = serde_json::to_string_pretty(meta) {
            let _ = fs::write(self.backups_path(), content);
        }
    }

    pub fn set_note(&self, backup_file_name: &str, note: String) {
        let mut meta = self.load_backup_meta();
        meta.entry(backup_file_name.to_string()).or_default().note = Some(note);
        self.save_backup_meta(&meta);
    }

    pub fn create_backup(&self, save_file_id: &str, source: &Path) -> Result<Backup, String> {
        fs::create_dir_all(&self.backup_dir).map_err(|e| e.to_string())?;

        let timestamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S");
        let file_name = source
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("save");

        let backup_name = format!("{save_file_id}_{timestamp}_{file_name}");
        let backup_path = self.backup_dir.join(&backup_name);

        copy_recursive(source, &backup_path).map_err(|e| e.to_string())?;

        let backup = Backup {
            save_file_id: save_file_id.to_string(),
            backup_path,
            created_at: chrono::Local::now().to_rfc3339(),
            note: None,
        };

        Ok(backup)
    }

    pub fn restore_backup(&self, backup: &Backup, destination: &Path) -> Result<(), String> {
        copy_recursive(&backup.backup_path, destination).map_err(|e| e.to_string())
    }

    pub fn list_backups(&self, save_file_id: &str) -> Result<Vec<Backup>, String> {
        let mut backups = Vec::new();

        if !self.backup_dir.exists() {
            return Ok(backups);
        }

        let meta = self.load_backup_meta();
        let entries = fs::read_dir(&self.backup_dir)
            .map_err(|e| format!("Failed to read backup directory: {}", e))?;

        let prefix = format!("{save_file_id}_");

        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();

            if name.starts_with(&prefix) {
                let path = entry.path();
                if let Ok(metadata) = fs::metadata(&path) {
                    // Use local time to match create_backup, derived from mtime.
                    let created = metadata
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .and_then(|d| {
                            let secs = i64::try_from(d.as_secs()).ok()?;
                            chrono::DateTime::from_timestamp_secs(secs)
                        })
                        .map(|utc_dt| chrono::DateTime::<chrono::Local>::from(utc_dt).to_rfc3339())
                        .unwrap_or_default();

                    let note = meta.get(name.as_ref()).and_then(|m| m.note.clone());

                    let backup = Backup {
                        save_file_id: save_file_id.to_string(),
                        backup_path: path,
                        created_at: created,
                        note,
                    };
                    backups.push(backup);
                }
            }
        }

        backups.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(backups)
    }

    pub fn delete_backup(&self, backup: &Backup) -> Result<(), String> {
        remove_recursive(&backup.backup_path).map_err(|e| e.to_string())?;

        // Remove the metadata entry from backups.json.
        if let Some(file_name) = backup.backup_path.file_name().and_then(|n| n.to_str()) {
            let mut meta = self.load_backup_meta();
            if meta.remove(file_name).is_some() {
                self.save_backup_meta(&meta);
            }
        }

        Ok(())
    }

    pub fn delete_all_backups(&self, save_file_id: &str) -> Result<(), String> {
        let backups = self.list_backups(save_file_id)?;
        for backup in &backups {
            if let Err(e) = self.delete_backup(backup) {
                log::error!("Failed to delete backup {:?}: {}", backup.backup_path, e);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn temp_manager() -> (TempDir, SaveManager) {
        let dir = tempfile::tempdir().unwrap();
        let manager = SaveManager::with_dir(dir.path().to_path_buf());
        (dir, manager)
    }

    fn write_save_file(dir: &TempDir, name: &str, content: &str) -> PathBuf {
        let path = dir.path().join(name);
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn test_create_backup_produces_file() {
        let (dir, manager) = temp_manager();
        let save = write_save_file(&dir, "save.dat", "save data");

        let backup = manager.create_backup("abc123", &save).unwrap();
        assert!(backup.backup_path.exists());
        assert_eq!(backup.save_file_id, "abc123");
        assert!(backup.note.is_none());
    }

    #[test]
    fn test_create_backup_filename_contains_id_and_original_name() {
        let (dir, manager) = temp_manager();
        let save = write_save_file(&dir, "save.dat", "data");

        let backup = manager.create_backup("myid", &save).unwrap();
        let name = backup.backup_path.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("myid_"));
        assert!(name.ends_with("_save.dat"));
    }

    #[test]
    fn test_list_backups_returns_created_backups() {
        let (dir, manager) = temp_manager();
        let save1 = write_save_file(&dir, "save1.dat", "data1");
        let save2 = write_save_file(&dir, "save2.dat", "data2");

        manager.create_backup("gid", &save1).unwrap();
        manager.create_backup("gid", &save2).unwrap();

        let backups = manager.list_backups("gid").unwrap();
        assert_eq!(backups.len(), 2);
    }

    #[test]
    fn test_list_backups_only_returns_matching_id() {
        let (dir, manager) = temp_manager();
        let save = write_save_file(&dir, "save.dat", "data");

        manager.create_backup("game1", &save).unwrap();
        manager.create_backup("game2", &save).unwrap();

        let backups = manager.list_backups("game1").unwrap();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].save_file_id, "game1");
    }

    #[test]
    fn test_restore_backup() {
        let (dir, manager) = temp_manager();
        let save = write_save_file(&dir, "save.dat", "original");

        let backup = manager.create_backup("gid", &save).unwrap();

        // Overwrite the save with new content.
        fs::write(&save, "modified").unwrap();
        assert_eq!(fs::read_to_string(&save).unwrap(), "modified");

        manager.restore_backup(&backup, &save).unwrap();
        assert_eq!(fs::read_to_string(&save).unwrap(), "original");
    }

    #[test]
    fn test_set_note_persists_in_backups_json() {
        let (dir, manager) = temp_manager();
        let save = write_save_file(&dir, "save.dat", "data");

        let backup = manager.create_backup("gid", &save).unwrap();
        let file_name = backup
            .backup_path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();

        manager.set_note(&file_name, "before boss".to_string());

        let backups = manager.list_backups("gid").unwrap();
        assert_eq!(backups[0].note.as_deref(), Some("before boss"));
    }

    #[test]
    fn test_delete_backup_removes_file_and_metadata() {
        let (dir, manager) = temp_manager();
        let save = write_save_file(&dir, "save.dat", "data");

        let backup = manager.create_backup("gid", &save).unwrap();
        let file_name = backup
            .backup_path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        manager.set_note(&file_name, "a note".to_string());

        manager.delete_backup(&backup).unwrap();

        assert!(!backup.backup_path.exists());

        // Metadata entry should be gone from backups.json.
        let meta = manager.load_backup_meta();
        assert!(!meta.contains_key(&file_name));
    }

    #[test]
    fn test_delete_all_backups() {
        let (dir, manager) = temp_manager();
        let save = write_save_file(&dir, "save.dat", "data");

        manager.create_backup("gid", &save).unwrap();
        manager.create_backup("gid", &save).unwrap();
        manager.create_backup("other", &save).unwrap();

        manager.delete_all_backups("gid").unwrap();

        assert_eq!(manager.list_backups("gid").unwrap().len(), 0);
        // Other game's backups untouched.
        assert_eq!(manager.list_backups("other").unwrap().len(), 1);
    }
}
