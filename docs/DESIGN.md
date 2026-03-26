# Game Saver - High Level Design Document

## 1. Project Overview

**Project Name:** Game Saver  
**Type:** Desktop GUI Application (Linux)  
**Tech Stack:** Rust 2024 edition + GTK 4 (gtk-rs)

**Purpose:** A tool for managing game save files on Linux. Users can register save files via a file picker and create, restore, or delete timestamped backups through the GUI.

## 2. Core Functionality

### 2.1 Save File Management
- **Register save files** - Add save file paths manually via file picker
- **Remove save files** - Unregister a previously added save file
- **Backup creation** - Create timestamped copies of save files
- **Restore backups** - Restore a save file from a previous backup (with confirmation dialog)
- **Delete backups** - Remove individual backup files

### 2.2 User Input Methods
1. **Manual path entry** - User selects a file via GTK file picker
2. **Registry selection** - User selects from a list of known games (future)

## 3. Architecture

```
src/
├── main.rs           # Entry point, GTK app initialization, all UI
├── save_manager.rs   # Core logic: backup/restore operations
├── registry.rs       # Save file registry (JSON persistence)
├── models.rs         # Data structures (SaveFile, Backup)
└── util.rs           # Shared utilities (ID generation)
```

### Key Modules

**save_manager.rs**
- `create_backup(save_file_id: &str, source: &Path) -> Result<Backup, String>`
- `restore_backup(backup: &Backup, destination: &Path) -> Result<(), String>`
- `list_backups(save_file_id: &str) -> Vec<Backup>`

**registry.rs**
- Load/save registry from JSON (stored in XDG config dir)
- `get_save_files() -> &[SaveFile]`
- `add_save_file(save_file: SaveFile) -> Result<(), String>`
- `remove_save_file(id: &str) -> Result<(), String>`

**models.rs**
```rust
struct SaveFile {
    id: String,
    game_name: String,   // derived from parent directory and file name
    path: PathBuf,
}

struct Backup {
    id: String,
    save_file_id: String,
    backup_path: PathBuf,
    created_at: String,  // RFC 3339, local timezone
}
```

**util.rs**
- `new_id() -> String` - time-based unique ID used for `SaveFile.id` and `Backup.id`

## 4. UI Design (GTK 4)

### 4.1 Main Window Layout
```
┌─────────────────────────────────────────────────┐
│                  Game Saver                     │
├──────────────────┬──────────────────────────────┤
│ Saved Games      │ Select a save file to manage │
│                  │ backups                      │
│  - save.dat      ├──────────────────────────────┤
│  - user.sfs      │ [Create Backup] [Restore]    │
│                  │ [Delete Backup]              │
│                  ├──────────────────────────────┤
│                  │ Backup History               │
│                  │  - id_2024-01-01_120000.dat  │
│                  │  - id_2024-01-02_150000.dat  │
├──────────────────┤                              │
│ [Add...][Remove] │                              │
└──────────────────┴──────────────────────────────┘
```

### 4.2 UI Components
- **Sidebar (ListBox)**: List of registered save files; "Add..." and "Remove" buttons at the bottom
- **Action bar**: "Create Backup", "Restore", "Delete Backup" buttons
- **Backup History (ListBox)**: Shows backup filenames for the selected save file, sorted newest-first

### 4.3 Dialogs
- **Add Save File Dialog**: GTK `FileDialog` to select a save file — **implemented**
- **Restore Confirmation Dialog**: `AlertDialog` confirming overwrite before restoring — **implemented**
- **Remove Save Dialog**: `AlertDialog` asking whether to keep or delete associated backups — **implemented**
- **Error Dialog**: `AlertDialog` shown on any operation failure — **implemented**

## 5. Data Storage

### 5.1 XDG Base Directory Compliance
- **Config**: `~/.config/game-saver/data.json` (save file registry)
- **Data**: `~/.local/share/game-saver/backups/` (backup files)

### 5.2 Registry Format (data.json)
```json
{
  "save_files": [
    {
      "id": "000000006800000012a1bc",
      "game_name": "save.dat",
      "path": "/home/user/.local/share/SomeGame/save.dat"
    }
  ]
}
```

### 5.3 Backup File Naming
Backup files are stored in the backups directory with the naming scheme:
```
{save_file_id}_{YYYY-MM-DD}_{HHmmSS}_{original_filename}
```
Example: `000000006800000012a1bc_2024-01-01_120000_save.dat`

## 6. Implementation Phases

### Phase 1: MVP (Completed)
- [x] Set up GTK 4 project with dependencies
- [x] Create basic window with sidebar + detail panel layout
- [x] Implement manual save file registration (file picker)
- [x] Implement save file removal (with option to clean up orphaned backups)
- [x] Implement backup creation (copy with timestamp)
- [x] Implement restore from backup (with confirmation dialog)
- [x] Implement backup deletion
- [x] Basic backup list display with safe state tracking

### Phase 2: Registry & Polish (In Progress)
- [x] Add save file registry JSON storage
- [x] Confirmation dialogs for destructive actions
- [x] Error handling with user-friendly messages (AlertDialog)
- [x] Smarter default game names (parent directory + filename)
- [ ] **Toast Notifications**: Use Libadwaita `ToastOverlay` for non-blocking success messages (e.g., "Backup created").
- [ ] **Editable Game Names**: Allow users to manually rename registered games in the sidebar.
- [ ] **Backup Notes / Labels**: Add a `note` field to `Backup` to allow users to describe specific backups (e.g., "Before final boss").

### Phase 3: Core Features & Compatibility (Planned)
- [ ] **Directory Support**: Allow selecting entire folders (not just single files) via the file picker, and copy/zip the directory for backup. Crucial for modern game compatibility.
- [ ] **Async File Operations**: Move file copying/deleting to background threads (`gio::File::copy_async` or `glib::MainContext::channel`) to prevent freezing the UI on large saves.
- [ ] **Auto-Detect Known Games**: Scan standard Linux and Steam Proton paths (e.g., `compatdata/.../pfx`) to automatically suggest save locations for popular games.
- [ ] **File Watching**: Use a crate like `notify` to watch original save paths for modifications and prompt the user to backup.

### Phase 4: Future Enhancements
- [ ] Pre-defined game registry database (popular Linux games mapping)
- [ ] Backup scheduling/automation
- [ ] Cloud backup support (optional)

## 7. Dependencies

```toml
[dependencies]
gtk4 = { version = "0.11", features = ["v4_20"] }
glib = "0.22"
gio = "0.22"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
chrono = { version = "0.4", features = ["serde"] }
dirs = "6.0"
log = "0.4"
env_logger = "0.11"

[dev-dependencies]
tempfile = "3"
```

## 8. References

- GTK 4 Book: https://gtk-rs.org/gtk4-rs/stable/latest/book/
- Project Setup: https://gtk-rs.org/gtk4-rs/stable/latest/book/project_setup.html
- XDG Base Directory Spec: https://specifications.freedesktop.org/basedir-spec/basedir-spec-latest.html
