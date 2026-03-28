# Game Saver - High Level Design Document

## 1. Project Overview

**Project Name:** Game Saver  
**Type:** Desktop GUI Application (Linux)  
**Tech Stack:** Rust 2024 edition + GTK 4 + Libadwaita

**Purpose:** A tool for managing game save files on Linux. Users can register save files or folders via a file picker and create, restore, or delete timestamped backups through the GUI.

## 2. Core Functionality

### 2.1 Save File Management
- **Register save files/folders** - Add file or directory paths via GTK file picker
- **Remove save files** - Unregister a previously added entry (with option to delete backups)
- **Rename games** - Edit the display name of a registered save file
- **Backup creation** - Create timestamped copies of save files or directories
- **Restore backups** - Restore a save file from a previous backup (with confirmation dialog)
- **Delete backups** - Remove individual backup files
- **Backup notes** - Attach a short text note to any backup

## 3. Architecture

```
src/
├── main.rs           # Entry point, GTK/Adwaita UI, all signal handlers
├── save_manager.rs   # Core logic: backup/restore/notes operations
├── registry.rs       # Save file registry (JSON persistence)
├── models.rs         # Data structures (SaveFile, Backup)
└── util.rs           # Utilities: ID generation, recursive copy/remove
```

### Key Modules

**save_manager.rs**
- `create_backup(save_file_id: &str, source: &Path) -> Result<Backup, String>`
- `restore_backup(backup: &Backup, destination: &Path) -> Result<(), String>`
- `list_backups(save_file_id: &str) -> Result<Vec<Backup>, String>`
- `delete_all_backups(save_file_id: &str) -> Result<(), String>`
- `set_note(backup_file_name: &str, note: String)`

**registry.rs**
- Load/save registry from JSON (stored in XDG config dir)
- `get_save_files() -> &[SaveFile]`
- `add_save_file(save_file: SaveFile) -> Result<(), String>`
- `remove_save_file(id: &str) -> Result<(), String>`
- `update_save_file(id: &str, new_name: String) -> Result<(), String>`

**models.rs**
```rust
struct SaveFile {
    id: String,
    game_name: String,   // derived from parent directory + file name; user-editable
    path: PathBuf,
}

struct Backup {
    save_file_id: String,
    backup_path: PathBuf,
    created_at: String,      // RFC 3339, derived from file mtime
    note: Option<String>,    // user-supplied label
}

impl Backup {
    fn display_time(&self) -> String  // formatted "YYYY-MM-DD  HH:MM:SS"
    fn original_name(&self) -> String // strips id+timestamp prefix from filename
}
```

**util.rs**
- `new_id() -> String` — time-based unique ID
- `copy_recursive(src, dst) -> io::Result<()>` — copies file or directory tree
- `remove_recursive(path) -> io::Result<()>` — removes file or directory tree

## 4. UI Design (GTK 4 + Libadwaita)

### 4.1 Main Window Layout
```
┌────────────────────────────────────────────────────────┐
│                     Game Saver                         │
├─────────────────────┬──────────────────────────────────┤
│ Saved Games         │ <Selected Game Name>             │
├─────────────────────┼──────────────────────────────────┤
│  Elden Ring         │ [Create Backup][Restore][Note]   │
│  Hollow Knight      │        [Delete]                  │
│                     ├──────────────────────────────────┤
│                     │ Date         File Name   Note    │
│                     │ 2026-03-26   save.dat            │
│                     │ 2026-03-25   save.dat   pre-boss │
├─────────────────────┤                                  │
│[Add File][Add Folder│                                  │
│ ][Edit][Remove]     │                                  │
└─────────────────────┴──────────────────────────────────┘
```

### 4.2 UI Components
- **Sidebar** (`NavigationSplitView` + `ListBox`): registered save files with accent highlight on selection; "Add File", "Add Folder", "Edit", "Remove" buttons at the bottom; unified background colour (`@window_bg_color`) across the entire panel
- **Detail header bar**: shows the selected game's name via `NavigationPage.set_title()`
- **Action bar**: "Create Backup", "Restore", "Note", "Delete" buttons; context-sensitive sensitivity
- **Backup list** (`ColumnView`): sortable Date, File Name, and Note columns; sorted newest-first by default
- **Toast overlay** (`ToastOverlay`): non-blocking success feedback for all operations

### 4.3 Dialogs
- **Add Save File / Folder**: GTK `FileDialog` (file or folder mode)
- **Edit Game Name**: `libadwaita::Window` with `ToolbarView` + `HeaderBar` + `Entry`
- **Edit Note**: same pattern as Edit Game Name
- **Restore Confirmation**: `libadwaita::Window` with `ToolbarView` + `HeaderBar` + destructive "Restore" button
- **Remove Save**: `libadwaita::AlertDialog` with "Keep Backups" / "Delete All" choices
- **Error**: `libadwaita::AlertDialog` with a single "OK" response

## 5. Data Storage

### 5.1 XDG Base Directory Compliance
- **Config**: `~/.config/game-saver/data.json` (save file registry)
- **Data**: `~/.local/share/game-saver/backups/` (backup files + backups.json metadata)

### 5.2 Registry Format (data.json)
```json
{
  "save_files": [
    {
      "id": "000000006800000012a1bc",
      "game_name": "Elden Ring/save.dat",
      "path": "/home/user/.local/share/EldenRing/save.dat"
    }
  ]
}
```

### 5.3 Backup File Naming
```
{save_file_id}_{YYYY-MM-DD}_{HHmmSS}_{original_filename}
```
Example: `000000006800000012a1bc_2026-03-26_213819_save.dat`

Directories are stored as a directory with the same naming scheme.

### 5.4 Backup Metadata (backups.json)
Stored alongside backups at `~/.local/share/game-saver/backups/backups.json`:
```json
{
  "000000006800000012a1bc_2026-03-26_213819_save.dat": {
    "note": "before final boss"
  }
}
```
Keys are backup file/directory names. The `BackupMeta` struct currently holds `note` and can be extended with additional fields (tags, favourites, etc.) without breaking existing data.

## 6. Implementation Phases

### Phase 1: MVP (Completed)
- [x] GTK 4 + Libadwaita project setup
- [x] `NavigationSplitView` window with sidebar and detail panel
- [x] Manual save file registration via file picker
- [x] Save file removal (with option to clean up backups)
- [x] Backup creation (timestamped copy)
- [x] Restore from backup (with confirmation dialog)
- [x] Backup deletion
- [x] Basic backup list display

### Phase 2: Polish & Features (Completed)
- [x] JSON registry persistence (XDG config dir)
- [x] Libadwaita `AlertDialog` for all confirmations and errors
- [x] Toast notifications (`ToastOverlay`) for non-blocking feedback
- [x] Editable game names (Edit dialog + registry persistence)
- [x] Backup notes (`note` field, Edit Note dialog, `backups.json` storage)
- [x] Folder support (recursive copy/remove via `util.rs`)
- [x] `ColumnView` with sortable Date, File Name, Note columns
- [x] Sidebar selection highlight (CSS fix for `transparent-bg`)
- [x] Detail header bar shows active game name

### Phase 3: Core Features (Planned)
- [ ] **Async File Operations**: Move file copying/deleting off the main thread to prevent UI freezes on large saves
- [ ] **Auto-Detect Known Games**: Scan standard Linux/Steam Proton paths to suggest save locations automatically
- [ ] **File Watching**: Watch registered save paths with `notify` and prompt the user to backup on change

### Phase 4: Future Enhancements
- [ ] Pre-defined game database (popular Linux games)
- [ ] Backup scheduling/automation
- [ ] Cloud backup support

## 7. Dependencies

```toml
[dependencies]
gtk4 = { version = "0.11", features = ["v4_20"] }
libadwaita = { version = "0.7" }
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
- Libadwaita Rust docs: https://world.pages.gitlab.gnome.org/Rust/libadwaita-rs/stable/latest/docs/libadwaita/
- XDG Base Directory Spec: https://specifications.freedesktop.org/basedir-spec/basedir-spec-latest.html
