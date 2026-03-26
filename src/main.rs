use gtk4::prelude::*;
use gtk4::{
    ListBox, Orientation, ScrolledWindow, SelectionMode,
};
use libadwaita::prelude::*;
use libadwaita::{
    ActionRow, Application, ApplicationWindow, HeaderBar, NavigationSplitView,
    NavigationPage, ToolbarView,
};
use std::cell::RefCell;
use std::rc::Rc;
use glib::signal::SignalHandlerId;

mod models;
mod registry;
mod save_manager;
mod util;

use models::{SaveFile, Backup};
use registry::Registry;
use save_manager::SaveManager;

// ---------------------------------------------------------------------------
// Application state
// ---------------------------------------------------------------------------

struct AppState {
    registry: Registry,
    save_manager: SaveManager,
    /// Index into `registry.get_save_files()`.
    selected_save: Option<usize>,
    /// The currently selected backup.
    selected_backup: Option<Backup>,
    /// Cache of the currently displayed backups.
    current_backups: Vec<Backup>,
}

impl AppState {
    fn new() -> Self {
        Self {
            registry: Registry::new(),
            save_manager: SaveManager::new(),
            selected_save: None,
            selected_backup: None,
            current_backups: Vec::new(),
        }
    }
}

const APP_ID: &str = "org.gamesaver.GameSaver";

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

fn main() -> glib::ExitCode {
    env_logger::init();
    log::info!("Game Saver starting");

    let app = Application::builder()
        .application_id(APP_ID)
        .build();

    app.connect_activate(build_ui);
    app.run()
}

// ---------------------------------------------------------------------------
// Error dialog
// ---------------------------------------------------------------------------

fn show_error(window: &ApplicationWindow, message: &str) {
    log::error!("{message}");
    let dialog = gtk4::AlertDialog::builder()
        .message("Error")
        .detail(message)
        .build();
    dialog.show(Some(window));
}

// ---------------------------------------------------------------------------
// Backup list refresh
//
// Takes the Rc so it can do its own scoped borrows around every GTK call
// that may fire signals. The backup list's row-selected handler is blocked
// for the duration to prevent re-entrant borrows.
// ---------------------------------------------------------------------------

fn refresh_backup_list(
    backup_list: &ListBox,
    row_selected_id: &SignalHandlerId,
    state: &Rc<RefCell<AppState>>,
    window: &ApplicationWindow,
    restore_btn: &gtk4::Button,
    delete_btn: &gtk4::Button,
) {
    // Block the row-selected signal so that unselect_all / append / remove
    // cannot re-enter this code or any borrow that the caller holds.
    backup_list.block_signal(row_selected_id);
    state.borrow_mut().selected_backup = None;
    restore_btn.set_sensitive(false);
    delete_btn.set_sensitive(false);

    backup_list.unselect_all();
    while let Some(child) = backup_list.first_child() {
        backup_list.remove(&child);
    }

    let (selected_save, save_id, game_name) = {
        let st = state.borrow();
        let info = st.selected_save.and_then(|idx| {
            st.registry.get_save_files().get(idx).map(|sf| (sf.id.clone(), sf.game_name.clone()))
        });
        (st.selected_save, info.as_ref().map(|i| i.0.clone()), info.map(|i| i.1))
    };

    if selected_save.is_some() {
        let backups_result = {
            let st = state.borrow();
            st.save_manager.list_backups(save_id.as_deref().unwrap_or(""))
        };

        let backups = match backups_result {
            Ok(b) => b,
            Err(e) => {
                show_error(window, &e);
                Vec::new()
            }
        };

        state.borrow_mut().current_backups = backups.clone();

        log::debug!(
            "refresh_backup_list: {} backup(s) for {:?}",
            backups.len(),
            game_name
        );

        if backups.is_empty() {
            let row = libadwaita::ActionRow::new();
            row.set_title("No backups yet");
            row.set_sensitive(false);
            backup_list.append(&row);
        } else {
            for backup in &backups {
                let row = libadwaita::ActionRow::new();

                // Parse the RFC 3339 timestamp and format it nicely.
                let display_time = chrono::DateTime::parse_from_rfc3339(&backup.created_at)
                    .map(|dt| dt.format("%Y-%m-%d  %H:%M:%S").to_string())
                    .unwrap_or_else(|_| backup.created_at.clone());

                let file_name = backup
                    .backup_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown");

                // Strip the leading save_file_id + timestamp prefix to show only the original name.
                // Format: {save_file_id}_{YYYY-MM-DD}_{HHmmSS}_{original_name}
                let original_name = file_name
                    .splitn(4, '_')
                    .nth(3)
                    .unwrap_or(file_name);

                row.set_title(&display_time);
                row.set_subtitle(original_name);
                backup_list.append(&row);
            }
        }
    } else {
        let row = libadwaita::ActionRow::new();
        row.set_title("Select a save file");
        row.set_sensitive(false);
        backup_list.append(&row);
    }

    backup_list.unblock_signal(row_selected_id);
}

// ---------------------------------------------------------------------------
// UI construction
// ---------------------------------------------------------------------------

fn build_ui(app: &libadwaita::Application) {
    log::debug!("build_ui");
    let state: Rc<RefCell<AppState>> = Rc::new(RefCell::new(AppState::new()));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Game Saver")
        .default_width(960)
        .default_height(640)
        .build();

    // -----------------------------------------------------------------------
    // Left panel: save file list
    // -----------------------------------------------------------------------

    let save_list = ListBox::new();
    save_list.set_selection_mode(SelectionMode::Single);
    save_list.add_css_class("navigation-sidebar");

    // Populate from registry.
    {
        let st = state.borrow();
        for sf in st.registry.get_save_files() {
            save_list.append(&make_save_row(&sf.game_name, &sf.path.display().to_string()));
        }
    }

    let save_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .child(&save_list)
        .build();

    let sidebar_box = gtk4::Box::new(Orientation::Vertical, 0);
    sidebar_box.append(&save_scroll);

    // Sidebar button row.
    let add_btn = gtk4::Button::with_label("Add Save File");
    add_btn.add_css_class("flat");
    add_btn.set_icon_name("list-add-symbolic");
    add_btn.set_label("Add");
    add_btn.set_tooltip_text(Some("Register a save file"));

    let remove_btn = gtk4::Button::with_label("Remove");
    remove_btn.add_css_class("flat");
    remove_btn.set_icon_name("list-remove-symbolic");
    remove_btn.set_label("Remove");
    remove_btn.set_tooltip_text(Some("Unregister selected save file"));
    remove_btn.set_sensitive(false);

    let btn_box = gtk4::Box::new(Orientation::Horizontal, 0);
    btn_box.add_css_class("toolbar");
    btn_box.append(&add_btn);
    btn_box.append(&remove_btn);
    sidebar_box.append(&btn_box);

    let sidebar_toolbar = ToolbarView::builder()
        .content(&sidebar_box)
        .build();
    sidebar_toolbar.add_top_bar(&HeaderBar::new());

    let sidebar_page = NavigationPage::builder()
        .title("Saved Games")
        .child(&sidebar_toolbar)
        .build();

    // -----------------------------------------------------------------------
    // Right panel: backup list + action buttons
    // -----------------------------------------------------------------------

    let backup_list = ListBox::new();
    backup_list.set_selection_mode(SelectionMode::Single);
    backup_list.add_css_class("boxed-list");

    let backup_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .margin_start(12)
        .margin_end(12)
        .margin_top(12)
        .margin_bottom(12)
        .child(&backup_list)
        .build();

    // Action buttons.
    let backup_btn = gtk4::Button::builder()
        .label("Create Backup")
        .tooltip_text("Copy current save file to backup storage")
        .build();
    backup_btn.add_css_class("suggested-action");
    backup_btn.set_sensitive(false);

    let restore_btn = gtk4::Button::builder()
        .label("Restore")
        .tooltip_text("Restore selected backup over the current save file")
        .build();
    restore_btn.set_sensitive(false);

    let delete_btn = gtk4::Button::builder()
        .label("Delete")
        .tooltip_text("Delete selected backup")
        .build();
    delete_btn.add_css_class("destructive-action");
    delete_btn.set_sensitive(false);

    // Connect row-selected and keep the handler ID for blocking.
    let state_backup_sel = state.clone();
    let row_selected_id: Rc<RefCell<Option<SignalHandlerId>>> = Rc::new(RefCell::new(None));
    let row_selected_id_clone = row_selected_id.clone();

    let handler_id = backup_list.connect_row_selected({
        let restore_btn = restore_btn.clone();
        let delete_btn = delete_btn.clone();
        move |_, row| {
            log::debug!("Backup row selected: {:?}", row.map(|r| r.index()));
            let mut st = state_backup_sel.borrow_mut();
            if let Some(r) = row {
                let idx: usize = r.index().try_into().unwrap_or(0);
                if idx < st.current_backups.len() {
                    st.selected_backup = Some(st.current_backups[idx].clone());
                    restore_btn.set_sensitive(true);
                    delete_btn.set_sensitive(true);
                    return;
                }
            }
            st.selected_backup = None;
            restore_btn.set_sensitive(false);
            delete_btn.set_sensitive(false);
        }
    });
    *row_selected_id.borrow_mut() = Some(handler_id);

    let actions_box = gtk4::Box::new(Orientation::Horizontal, 8);
    actions_box.set_margin_start(12);
    actions_box.set_margin_end(12);
    actions_box.set_margin_top(8);
    actions_box.set_margin_bottom(4);
    actions_box.append(&backup_btn);
    actions_box.append(&restore_btn);
    actions_box.append(&delete_btn);

    let detail_box = gtk4::Box::new(Orientation::Vertical, 0);
    detail_box.append(&actions_box);
    detail_box.append(&backup_scroll);

    let detail_toolbar = ToolbarView::builder().content(&detail_box).build();
    detail_toolbar.add_top_bar(&HeaderBar::new());

    let detail_page = NavigationPage::builder()
        .title("Backups")
        .child(&detail_toolbar)
        .build();

    // -----------------------------------------------------------------------
    // Split view
    // -----------------------------------------------------------------------

    let split_view = NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&detail_page)
        .min_sidebar_width(240.0)
        .max_sidebar_width(300.0)
        .build();

    window.set_content(Some(&split_view));

    // -----------------------------------------------------------------------
    // Wire up signals
    // -----------------------------------------------------------------------

    // Sidebar selection → refresh backup list.
    {
        let state_s = state.clone();
        let backup_list_s = backup_list.clone();
        let rsid = row_selected_id_clone.clone();
        let remove_btn_s = remove_btn.clone();
        let backup_btn_s = backup_btn.clone();
        let window_s = window.clone();
        let restore_btn_s = restore_btn.clone();
        let delete_btn_s = delete_btn.clone();
        save_list.connect_row_selected(move |_, row| {
            log::debug!("Save row selected: {:?}", row.map(|r| r.index()));
            {
                let mut st = state_s.borrow_mut();
                st.selected_save = row.and_then(|r| r.index().try_into().ok());
                st.selected_backup = None;
            }
            if row.is_some() {
                remove_btn_s.set_sensitive(true);
                backup_btn_s.set_sensitive(true);
            } else {
                remove_btn_s.set_sensitive(false);
                backup_btn_s.set_sensitive(false);
            }
            if let Some(id) = rsid.borrow().as_ref() {
                refresh_backup_list(&backup_list_s, id, &state_s, &window_s, &restore_btn_s, &delete_btn_s);
            }
        });
    }

    // Add save file.
    {
        let state_a = state.clone();
        let save_list_a = save_list.clone();
        let window_a = window.clone();
        add_btn.connect_clicked(move |_| {
            on_add_save(state_a.clone(), save_list_a.clone(), window_a.clone());
        });
    }

    // Remove save file.
    {
        let state_r = state.clone();
        let save_list_r = save_list.clone();
        let backup_list_r = backup_list.clone();
        let rsid = row_selected_id_clone.clone();
        let window_r = window.clone();
        let restore_btn_r = restore_btn.clone();
        let delete_btn_r = delete_btn.clone();
        remove_btn.connect_clicked(move |_| {
            on_remove_save(
                state_r.clone(),
                save_list_r.clone(),
                backup_list_r.clone(),
                rsid.clone(),
                window_r.clone(),
                restore_btn_r.clone(),
                delete_btn_r.clone(),
            );
        });
    }

    // Create backup.
    {
        let state_b = state.clone();
        let backup_list_b = backup_list.clone();
        let rsid = row_selected_id_clone.clone();
        let window_b = window.clone();
        let restore_btn_b = restore_btn.clone();
        let delete_btn_b = delete_btn.clone();
        backup_btn.connect_clicked(move |_| {
            on_create_backup(
                state_b.clone(),
                backup_list_b.clone(),
                rsid.clone(),
                window_b.clone(),
                restore_btn_b.clone(),
                delete_btn_b.clone(),
            );
        });
    }

    // Restore backup.
    {
        let state_rs = state.clone();
        let window_rs = window.clone();
        restore_btn.connect_clicked(move |_| {
            on_restore_backup(state_rs.clone(), window_rs.clone());
        });
    }

    // Delete backup.
    {
        let state_d = state.clone();
        let backup_list_d = backup_list.clone();
        let rsid = row_selected_id_clone.clone();
        let window_d = window.clone();
        let restore_btn_d = restore_btn.clone();
        let delete_btn_d = delete_btn.clone();
        delete_btn.connect_clicked(move |_| {
            on_delete_backup(
                state_d.clone(),
                backup_list_d.clone(),
                rsid.clone(),
                window_d.clone(),
                restore_btn_d.clone(),
                delete_btn_d.clone(),
            );
        });
    }

    // Initial render.
    if let Some(id) = row_selected_id.borrow().as_ref() {
        refresh_backup_list(&backup_list, id, &state, &window, &restore_btn, &delete_btn);
    }

    window.present();
}

// ---------------------------------------------------------------------------
// Widget helpers
// ---------------------------------------------------------------------------

fn make_save_row(name: &str, subtitle: &str) -> ActionRow {
    let row = ActionRow::new();
    row.set_title(name);
    row.set_subtitle(subtitle);
    row
}

// ---------------------------------------------------------------------------
// Action handlers
// ---------------------------------------------------------------------------

fn on_add_save(
    state: Rc<RefCell<AppState>>,
    save_list: ListBox,
    window: ApplicationWindow,
) {
    let dialog = gtk4::FileDialog::new();
    dialog.set_title("Select Save File");

    glib::MainContext::default().spawn_local(async move {
        match dialog.open_future(Some(&window)).await {
            Ok(file) => {
                if let Some(path) = file.path() {
                    let save_file = SaveFile::new(path);
                    let name = save_file.game_name.clone();
                    let subtitle = save_file.path.display().to_string();

                    let result = {
                        let mut st = state.borrow_mut();
                        st.registry.add_save_file(save_file)
                    };

                    match result {
                        Ok(()) => save_list.append(&make_save_row(&name, &subtitle)),
                        Err(e) => show_error(&window, &format!("Failed to add save file: {e}")),
                    }
                }
            }
            Err(e) => log::debug!("File dialog closed: {e:?}"),
        }
    });
}

fn on_remove_save(
    state: Rc<RefCell<AppState>>,
    save_list: ListBox,
    backup_list: ListBox,
    row_selected_id: Rc<RefCell<Option<SignalHandlerId>>>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    delete_btn: gtk4::Button,
) {
    let selected_row = save_list.selected_row();
    let Some(row) = selected_row else {
        show_error(&window, "No save file selected.");
        return;
    };
    let row_index: usize = match row.index().try_into() {
        Ok(i) => i,
        Err(_) => return,
    };

    let save_id = {
        let st = state.borrow();
        st.registry.get_save_files().get(row_index).map(|s| s.id.clone())
    };
    let Some(save_id) = save_id else {
        show_error(&window, "Save file not found in registry.");
        return;
    };

    let dialog = gtk4::AlertDialog::builder()
        .message("Remove Save File")
        .detail("Do you also want to delete all associated backups? This cannot be undone.")
        .buttons(["Cancel", "Keep Backups", "Delete All"])
        .cancel_button(0)
        .build();

    let window_clone = window.clone();
    dialog.choose(Some(&window), None::<&gio::Cancellable>, move |result| {
        let result_idx = result.unwrap_or(0);
        if result_idx == 0 {
            return; // Cancel
        }

        let delete_backups = result_idx == 2;

        let res = {
            let mut st = state.borrow_mut();
            if delete_backups
                && let Err(e) = st.save_manager.delete_all_backups(&save_id) {
                    show_error(&window_clone, &format!("Failed to delete backups: {}", e));
                }
            
            let r = st.registry.remove_save_file(&save_id);
            if r.is_ok() {
                st.selected_save = None;
                st.selected_backup = None;
            }
            r
        };

        match res {
            Ok(()) => {
                save_list.remove(&row);
                if let Some(id) = row_selected_id.borrow().as_ref() {
                    refresh_backup_list(&backup_list, id, &state, &window_clone, &restore_btn, &delete_btn);
                }
            }
            Err(e) => show_error(&window_clone, &format!("Failed to remove save file: {e}")),
        }
    });
}

fn on_create_backup(
    state: Rc<RefCell<AppState>>,
    backup_list: ListBox,
    row_selected_id: Rc<RefCell<Option<SignalHandlerId>>>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    delete_btn: gtk4::Button,
) {
    log::debug!("Create Backup clicked");

    let result = {
        let st = state.borrow();
        let Some(idx) = st.selected_save else {
            show_error(&window, "No save file selected.");
            return;
        };
        let Some(save_file) = st.registry.get_save_files().get(idx) else {
            show_error(&window, "Save file not found in registry.");
            return;
        };
        log::info!("Creating backup for: {:?}", save_file.path);
        st.save_manager.create_backup(&save_file.id, &save_file.path)
    };

    match result {
        Ok(_) => {
            log::info!("Backup created");
            if let Some(id) = row_selected_id.borrow().as_ref() {
                refresh_backup_list(&backup_list, id, &state, &window, &restore_btn, &delete_btn);
            }
        }
        Err(e) => show_error(&window, &format!("Failed to create backup: {e}")),
    }
}

fn on_restore_backup(state: Rc<RefCell<AppState>>, window: ApplicationWindow) {
    log::debug!("Restore clicked");

    let (backup, destination) = {
        let st = state.borrow();
        let Some(save_idx) = st.selected_save else {
            show_error(&window, "No save file selected.");
            return;
        };
        let Some(backup) = &st.selected_backup else {
            show_error(&window, "No backup selected.");
            return;
        };
        let Some(save_file) = st.registry.get_save_files().get(save_idx) else {
            show_error(&window, "Save file not found in registry.");
            return;
        };
        (backup.clone(), save_file.path.clone())
    };

    let dialog = gtk4::AlertDialog::builder()
        .message("Restore Backup?")
        .detail(format!(
            "Overwrite:\n  {}\n\nwith backup:\n  {}\n\nThis cannot be undone.",
            destination.display(),
            backup.backup_path.display(),
        ))
        .buttons(["Cancel", "Restore"])
        .cancel_button(0)
        .default_button(0)
        .build();

    let window_clone = window.clone();
    let save_manager = SaveManager::new();
    dialog.choose(Some(&window), None::<&gio::Cancellable>, move |result| {
        if result == Ok(1) {
            log::info!("Restoring {:?} → {:?}", backup.backup_path, destination);
            match save_manager.restore_backup(&backup, &destination) {
                Ok(()) => log::info!("Restore complete"),
                Err(e) => show_error(&window_clone, &format!("Restore failed: {e}")),
            }
        }
    });
}

fn on_delete_backup(
    state: Rc<RefCell<AppState>>,
    backup_list: ListBox,
    row_selected_id: Rc<RefCell<Option<SignalHandlerId>>>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    delete_btn: gtk4::Button,
) {
    log::debug!("Delete Backup clicked");

    let backup_path = {
        let st = state.borrow();
        let Some(save_idx) = st.selected_save else {
            show_error(&window, "No save file selected.");
            return;
        };
        let Some(backup) = &st.selected_backup else {
            show_error(&window, "No backup selected.");
            return;
        };
        let Some(_save_file) = st.registry.get_save_files().get(save_idx) else {
            show_error(&window, "Save file not found in registry.");
            return;
        };
        backup.backup_path.clone()
    };

    log::info!("Deleting: {:?}", backup_path);
    match std::fs::remove_file(&backup_path) {
        Ok(()) => {
            log::info!("Deleted");
            state.borrow_mut().selected_backup = None;
            if let Some(id) = row_selected_id.borrow().as_ref() {
                refresh_backup_list(&backup_list, id, &state, &window, &restore_btn, &delete_btn);
            }
        }
        Err(e) => show_error(&window, &format!("Failed to delete backup: {e}")),
    }
}
