use crate::models::SaveFile;
use std::fs;
use std::path::PathBuf;

#[derive(Debug)]
pub enum RegistryError {
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegistryError::Io(e) => write!(f, "I/O error: {e}"),
            RegistryError::Json(e) => write!(f, "JSON error: {e}"),
        }
    }
}

impl std::error::Error for RegistryError {}

impl From<std::io::Error> for RegistryError {
    fn from(e: std::io::Error) -> Self {
        RegistryError::Io(e)
    }
}

impl From<serde_json::Error> for RegistryError {
    fn from(e: serde_json::Error) -> Self {
        RegistryError::Json(e)
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct AppData {
    save_files: Vec<SaveFile>,
}

pub struct Registry {
    config_dir: PathBuf,
    data: AppData,
}

impl Registry {
    pub fn new() -> Self {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("game-saver");
        Self::with_dir(config_dir)
    }

    pub fn with_dir(config_dir: PathBuf) -> Self {
        let mut registry = Self {
            config_dir,
            data: AppData {
                save_files: Vec::new(),
            },
        };
        registry.load();
        registry
    }

    fn config_path(&self) -> PathBuf {
        self.config_dir.join("data.json")
    }

    pub fn load(&mut self) {
        let path = self.config_path();
        if path.exists()
            && let Ok(content) = fs::read_to_string(&path)
        {
            match serde_json::from_str::<AppData>(&content) {
                Ok(data) => self.data = data,
                Err(e) => log::warn!("Failed to parse registry data: {e}"),
            }
        }
    }

    pub fn save(&self) -> Result<(), RegistryError> {
        fs::create_dir_all(&self.config_dir)?;
        let content = serde_json::to_string_pretty(&self.data)?;
        fs::write(self.config_path(), content)?;
        Ok(())
    }

    pub fn add_save_file(&mut self, save_file: SaveFile) -> Result<(), String> {
        self.data.save_files.push(save_file);
        self.save().map_err(|e| e.to_string())
    }

    pub fn get_save_files(&self) -> &[SaveFile] {
        &self.data.save_files
    }

    pub fn update_save_file(&mut self, id: &str, new_name: String) -> Result<(), String> {
        if let Some(save) = self.data.save_files.iter_mut().find(|s| s.id == id) {
            save.game_name = new_name;
            self.save().map_err(|e| e.to_string())
        } else {
            Err("Save file not found".to_string())
        }
    }

    pub fn remove_save_file(&mut self, id: &str) -> Result<(), String> {
        let initial_len = self.data.save_files.len();
        self.data.save_files.retain(|s| s.id != id);
        if self.data.save_files.len() == initial_len {
            return Err("Save file not found".to_string());
        }
        self.save().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn temp_registry() -> (TempDir, Registry) {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::with_dir(dir.path().to_path_buf());
        (dir, registry)
    }

    fn make_save_file(name: &str) -> SaveFile {
        SaveFile {
            id: crate::util::new_id(),
            game_name: name.to_string(),
            path: PathBuf::from("/fake/path").join(name),
        }
    }

    #[test]
    fn test_add_and_get() {
        let (_dir, mut registry) = temp_registry();
        assert!(registry.get_save_files().is_empty());

        registry.add_save_file(make_save_file("Elden Ring")).unwrap();
        assert_eq!(registry.get_save_files().len(), 1);
        assert_eq!(registry.get_save_files()[0].game_name, "Elden Ring");
    }

    #[test]
    fn test_persist_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        {
            let mut registry = Registry::with_dir(dir.path().to_path_buf());
            registry.add_save_file(make_save_file("Hollow Knight")).unwrap();
        }
        // Reload from same dir.
        let registry = Registry::with_dir(dir.path().to_path_buf());
        assert_eq!(registry.get_save_files().len(), 1);
        assert_eq!(registry.get_save_files()[0].game_name, "Hollow Knight");
    }

    #[test]
    fn test_update_save_file() {
        let (_dir, mut registry) = temp_registry();
        let sf = make_save_file("Old Name");
        let id = sf.id.clone();
        registry.add_save_file(sf).unwrap();

        registry.update_save_file(&id, "New Name".to_string()).unwrap();
        assert_eq!(registry.get_save_files()[0].game_name, "New Name");
    }

    #[test]
    fn test_update_nonexistent_returns_error() {
        let (_dir, mut registry) = temp_registry();
        let result = registry.update_save_file("no-such-id", "Name".to_string());
        assert!(result.is_err());
    }

    #[test]
    fn test_remove_save_file() {
        let (_dir, mut registry) = temp_registry();
        let sf = make_save_file("Game");
        let id = sf.id.clone();
        registry.add_save_file(sf).unwrap();

        registry.remove_save_file(&id).unwrap();
        assert!(registry.get_save_files().is_empty());
    }

    #[test]
    fn test_remove_nonexistent_returns_error() {
        let (_dir, mut registry) = temp_registry();
        let result = registry.remove_save_file("no-such-id");
        assert!(result.is_err());
    }

    #[test]
    fn test_multiple_entries_preserved() {
        let (_dir, mut registry) = temp_registry();
        registry.add_save_file(make_save_file("Game A")).unwrap();
        registry.add_save_file(make_save_file("Game B")).unwrap();
        registry.add_save_file(make_save_file("Game C")).unwrap();

        let id_b = registry.get_save_files()[1].id.clone();
        registry.remove_save_file(&id_b).unwrap();

        let names: Vec<&str> = registry.get_save_files().iter().map(|s| s.game_name.as_str()).collect();
        assert_eq!(names, vec!["Game A", "Game C"]);
    }
}
