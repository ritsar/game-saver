use crate::models::Backup;
use crate::registry::Registry;
use crate::save_manager::SaveManager;

pub struct AppState {
    pub registry: Registry,
    pub save_manager: SaveManager,
    /// Index into `registry.get_save_files()`.
    pub selected_save: Option<usize>,
    /// The currently selected backup.
    pub selected_backup: Option<Backup>,
    /// Cache of the currently displayed backups (parallel to the backup store).
    pub current_backups: Vec<Backup>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            registry: Registry::new(),
            save_manager: SaveManager::new(),
            selected_save: None,
            selected_backup: None,
            current_backups: Vec::new(),
        }
    }
}
