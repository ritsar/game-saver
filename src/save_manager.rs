use crate::models::Backup;
use crate::util::{copy_recursive, new_id, remove_recursive};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct SaveManager {
    backup_dir: PathBuf,
}

impl SaveManager {
    pub fn new() -> Self {
        let backup_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("game-saver")
            .join("backups");

        if let Err(e) = fs::create_dir_all(&backup_dir) {
            log::error!("Failed to create backup directory: {e}");
        }

        Self { backup_dir }
    }

    fn notes_path(&self) -> PathBuf {
        self.backup_dir.join("notes.json")
    }

    fn load_notes(&self) -> HashMap<String, String> {
        let path = self.notes_path();
        if path.exists() {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(notes) = serde_json::from_str(&content) {
                    return notes;
                }
            }
        }
        HashMap::new()
    }

    fn save_notes(&self, notes: &HashMap<String, String>) {
        if let Ok(content) = serde_json::to_string_pretty(notes) {
            let _ = fs::write(self.notes_path(), content);
        }
    }

    pub fn set_note(&self, backup_file_name: &str, note: String) {
        let mut notes = self.load_notes();
        notes.insert(backup_file_name.to_string(), note);
        self.save_notes(&notes);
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
            id: new_id(),
            save_file_id: save_file_id.to_string(),
            backup_path,
            created_at: chrono::Local::now().to_rfc3339(),
            note: None,
        };

        Ok(backup)
    }

    pub fn restore_backup(&self, backup: &Backup, destination: &Path) -> Result<(), String> {
        copy_recursive(&backup.backup_path, destination).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_backups(&self, save_file_id: &str) -> Result<Vec<Backup>, String> {
        let mut backups = Vec::new();

        if !self.backup_dir.exists() {
            return Ok(backups);
        }

        let notes = self.load_notes();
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

                    let note = notes.get(name.as_ref()).cloned();

                    let backup = Backup {
                        id: new_id(),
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

    pub fn delete_all_backups(&self, save_file_id: &str) -> Result<(), String> {
        let backups = self.list_backups(save_file_id)?;
        for backup in backups {
            if let Err(e) = remove_recursive(&backup.backup_path) {
                log::error!("Failed to delete backup {:?}: {}", backup.backup_path, e);
            }
        }
        Ok(())
    }
}
