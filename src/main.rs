use gtk4::prelude::*;
use gtk4::{
    ColumnView, ColumnViewColumn, CustomSorter, Label, Orientation, ScrolledWindow,
    SingleSelection, SortListModel, SignalListItemFactory, ListBox, SelectionMode,
};
use libadwaita::prelude::*;
use libadwaita::{
    ActionRow, Application, ApplicationWindow, HeaderBar, NavigationSplitView,
    NavigationPage, ToolbarView, ToastOverlay, Toast,
};
use std::cell::RefCell;
use std::rc::Rc;
use glib::signal::SignalHandlerId;
use gio::ListStore;
use glib::BoxedAnyObject;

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
    /// Cache of the currently displayed backups (parallel to the backup store).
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
    let dialog = libadwaita::AlertDialog::builder()
        .heading("Error")
        .body(message)
        .build();
    dialog.add_response("ok", "OK");
    dialog.choose(Some(window), None::<&gio::Cancellable>, |_| {});
}

// ---------------------------------------------------------------------------
// Backup list refresh
//
// Blocks the backup selection-changed signal for the duration to prevent
// re-entrant borrows while clearing/repopulating the store.
// ---------------------------------------------------------------------------

fn refresh_backup_list(
    backup_store: &ListStore,
    selection_model: &SingleSelection,
    selection_changed_id: &SignalHandlerId,
    state: &Rc<RefCell<AppState>>,
    window: &ApplicationWindow,
    restore_btn: &gtk4::Button,
    note_btn: &gtk4::Button,
    delete_btn: &gtk4::Button,
) {
    selection_model.block_signal(selection_changed_id);
    state.borrow_mut().selected_backup = None;
    restore_btn.set_sensitive(false);
    note_btn.set_sensitive(false);
    delete_btn.set_sensitive(false);

    backup_store.remove_all();

    let (save_id, game_name) = {
        let st = state.borrow();
        let info = st.selected_save.and_then(|idx| {
            st.registry.get_save_files().get(idx).map(|sf| (sf.id.clone(), sf.game_name.clone()))
        });
        match info {
            Some((id, name)) => (Some(id), Some(name)),
            None => (None, None),
        }
    };

    if let Some(id) = save_id {
        let backups = match state.borrow().save_manager.list_backups(&id) {
            Ok(b) => b,
            Err(e) => {
                show_error(window, &e);
                Vec::new()
            }
        };

        log::debug!("refresh_backup_list: {} backup(s) for {:?}", backups.len(), game_name);

        state.borrow_mut().current_backups = backups.clone();
        for backup in backups {
            backup_store.append(&BoxedAnyObject::new(backup));
        }
    }

    selection_model.unblock_signal(selection_changed_id);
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
    // CSS
    // -----------------------------------------------------------------------

    let provider = gtk4::CssProvider::new();
    provider.load_from_string("
        .transparent-bg {
            background-color: transparent;
            background-image: none;
        }

        .transparent-bg > row:not(:selected) {
            background-color: transparent;
            background-image: none;
        }

        navigation-view-page.sidebar-page > background {
            background-color: @window_bg_color;
        }

        toolbarview.sidebar-toolbar > stack > background {
            background-color: @window_bg_color;
        }
    ");
    gtk4::style_context_add_provider_for_display(
        &gtk4::gdk::Display::default().unwrap(),
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    // -----------------------------------------------------------------------
    // Left panel: save file list
    // -----------------------------------------------------------------------

    let save_list = ListBox::new();
    save_list.set_selection_mode(SelectionMode::Single);
    save_list.add_css_class("navigation-sidebar");
    save_list.add_css_class("transparent-bg");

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

    // Sidebar button row.
    let add_file_btn = gtk4::Button::with_label("Add File");
    add_file_btn.add_css_class("flat");
    add_file_btn.set_icon_name("document-new-symbolic");
    add_file_btn.set_tooltip_text(Some("Register a save file"));

    let add_folder_btn = gtk4::Button::with_label("Add Folder");
    add_folder_btn.add_css_class("flat");
    add_folder_btn.set_icon_name("folder-new-symbolic");
    add_folder_btn.set_tooltip_text(Some("Register a save folder"));

    let edit_btn = gtk4::Button::with_label("Edit");
    edit_btn.add_css_class("flat");
    edit_btn.set_icon_name("document-edit-symbolic");
    edit_btn.set_tooltip_text(Some("Edit game name"));
    edit_btn.set_sensitive(false);

    let remove_btn = gtk4::Button::with_label("Remove");
    remove_btn.add_css_class("flat");
    remove_btn.set_icon_name("list-remove-symbolic");
    remove_btn.set_tooltip_text(Some("Unregister selected save file"));
    remove_btn.set_sensitive(false);

    let btn_box = gtk4::Box::new(Orientation::Horizontal, 4);
    btn_box.set_margin_top(6);
    btn_box.set_margin_bottom(6);
    btn_box.set_margin_start(6);
    btn_box.set_margin_end(6);
    btn_box.append(&add_file_btn);
    btn_box.append(&add_folder_btn);
    btn_box.append(&edit_btn);
    btn_box.append(&remove_btn);

    let sidebar_box = gtk4::Box::new(Orientation::Vertical, 0);
    sidebar_box.append(&save_scroll);
    sidebar_box.append(&btn_box);

    let sidebar_toolbar = ToolbarView::builder()
        .content(&sidebar_box)
        .build();
    sidebar_toolbar.add_css_class("sidebar-toolbar");
    sidebar_toolbar.add_top_bar(&HeaderBar::new());

    let sidebar_page = NavigationPage::builder()
        .title("Saved Games")
        .child(&sidebar_toolbar)
        .build();
    sidebar_page.add_css_class("sidebar-page");

    // -----------------------------------------------------------------------
    // Right panel: backup list + action buttons
    // -----------------------------------------------------------------------

    let backup_store = ListStore::new::<BoxedAnyObject>();
    let sort_model = SortListModel::new(Some(backup_store.clone()), None::<gtk4::Sorter>);
    let selection_model = SingleSelection::new(Some(sort_model.clone()));
    selection_model.set_autoselect(false);
    selection_model.set_can_unselect(true);

    let backup_list = ColumnView::new(Some(selection_model.clone()));
    backup_list.add_css_class("boxed-list");

    backup_list.append_column(&make_text_column("Date", true, |b: &Backup| b.display_time(), |b1, b2| b1.created_at.cmp(&b2.created_at)));
    backup_list.append_column(&make_text_column("File Name", true, |b: &Backup| b.original_name(), |b1, b2| b1.original_name().cmp(&b2.original_name())));
    backup_list.append_column(&make_text_column("Note", true, |b: &Backup| b.note.clone().unwrap_or_default(), |b1, b2| b1.note.as_deref().unwrap_or("").cmp(b2.note.as_deref().unwrap_or(""))));

    // Wire the column view's sorter back into the sort model.
    sort_model.set_sorter(backup_list.sorter().as_ref());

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
        .css_classes(["suggested-action"])
        .sensitive(false)
        .build();

    let restore_btn = gtk4::Button::builder()
        .label("Restore")
        .tooltip_text("Restore selected backup over the current save file")
        .sensitive(false)
        .build();

    let note_btn = gtk4::Button::builder()
        .label("Note")
        .tooltip_text("Add or edit a note for the selected backup")
        .sensitive(false)
        .build();

    let delete_btn = gtk4::Button::builder()
        .label("Delete")
        .tooltip_text("Delete selected backup")
        .css_classes(["destructive-action"])
        .sensitive(false)
        .build();

    // Connect selection-changed; store the handler ID for blocking during refresh.
    let selection_changed_id: Rc<SignalHandlerId> = Rc::new(selection_model.connect_selection_changed({
        let state = state.clone();
        let restore_btn = restore_btn.clone();
        let note_btn = note_btn.clone();
        let delete_btn = delete_btn.clone();
        move |model, _, _| {
            log::debug!("Backup selection changed: {:?}", model.selected());
            let mut st = state.borrow_mut();
            let idx = model.selected() as usize;
            let selected = idx < st.current_backups.len();
            st.selected_backup = selected.then(|| st.current_backups[idx].clone());
            restore_btn.set_sensitive(selected);
            note_btn.set_sensitive(selected);
            delete_btn.set_sensitive(selected);
        }
    }));

    let actions_box = gtk4::Box::new(Orientation::Horizontal, 8);
    actions_box.set_margin_start(12);
    actions_box.set_margin_end(12);
    actions_box.set_margin_top(8);
    actions_box.set_margin_bottom(4);
    actions_box.append(&backup_btn);
    actions_box.append(&restore_btn);
    actions_box.append(&note_btn);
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
    // Split view + toast overlay
    // -----------------------------------------------------------------------

    let split_view = NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&detail_page)
        .min_sidebar_width(240.0)
        .max_sidebar_width(300.0)
        .build();

    let toast_overlay = ToastOverlay::new();
    toast_overlay.set_child(Some(&split_view));
    window.set_content(Some(&toast_overlay));

    // -----------------------------------------------------------------------
    // Wire up signals
    // -----------------------------------------------------------------------

    // Sidebar selection → refresh backup list.
    save_list.connect_row_selected({
        let state = state.clone();
        let backup_store = backup_store.clone();
        let selection_model = selection_model.clone();
        let sid = selection_changed_id.clone();
        let edit_btn = edit_btn.clone();
        let remove_btn = remove_btn.clone();
        let backup_btn = backup_btn.clone();
        let window = window.clone();
        let restore_btn = restore_btn.clone();
        let note_btn = note_btn.clone();
        let delete_btn = delete_btn.clone();
        let detail_page = detail_page.clone();
        move |_, row| {
            log::debug!("Save row selected: {:?}", row.map(|r| r.index()));
            {
                let mut st = state.borrow_mut();
                st.selected_save = row.and_then(|r| r.index().try_into().ok());
                st.selected_backup = None;
            }
            let selected = row.is_some();
            edit_btn.set_sensitive(selected);
            remove_btn.set_sensitive(selected);
            backup_btn.set_sensitive(selected);
            let title = if selected {
                let st = state.borrow();
                st.selected_save
                    .and_then(|idx| st.registry.get_save_files().get(idx).map(|sf| sf.game_name.clone()))
                    .unwrap_or_else(|| "Backups".to_string())
            } else {
                "Backups".to_string()
            };
            detail_page.set_title(&title);
            refresh_backup_list(&backup_store, &selection_model, &sid, &state, &window, &restore_btn, &note_btn, &delete_btn);
        }
    });

    // Add save file / folder.
    add_file_btn.connect_clicked({
        let state = state.clone();
        let save_list = save_list.clone();
        let window = window.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| on_add_save(state.clone(), save_list.clone(), window.clone(), toast_overlay.clone(), false)
    });

    add_folder_btn.connect_clicked({
        let state = state.clone();
        let save_list = save_list.clone();
        let window = window.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| on_add_save(state.clone(), save_list.clone(), window.clone(), toast_overlay.clone(), true)
    });

    // Edit game name.
    edit_btn.connect_clicked({
        let state = state.clone();
        let save_list = save_list.clone();
        let window = window.clone();
        let toast_overlay = toast_overlay.clone();
        let detail_page = detail_page.clone();
        move |_| on_edit_save(state.clone(), save_list.clone(), window.clone(), toast_overlay.clone(), detail_page.clone())
    });

    // Remove save file.
    remove_btn.connect_clicked({
        let state = state.clone();
        let save_list = save_list.clone();
        let backup_store = backup_store.clone();
        let selection_model = selection_model.clone();
        let sid = selection_changed_id.clone();
        let window = window.clone();
        let restore_btn = restore_btn.clone();
        let note_btn = note_btn.clone();
        let delete_btn = delete_btn.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| on_remove_save(state.clone(), save_list.clone(), backup_store.clone(), selection_model.clone(), sid.clone(), window.clone(), restore_btn.clone(), note_btn.clone(), delete_btn.clone(), toast_overlay.clone())
    });

    // Create backup.
    backup_btn.connect_clicked({
        let state = state.clone();
        let backup_store = backup_store.clone();
        let selection_model = selection_model.clone();
        let sid = selection_changed_id.clone();
        let window = window.clone();
        let restore_btn = restore_btn.clone();
        let note_btn = note_btn.clone();
        let delete_btn = delete_btn.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| on_create_backup(state.clone(), backup_store.clone(), selection_model.clone(), sid.clone(), window.clone(), restore_btn.clone(), note_btn.clone(), delete_btn.clone(), toast_overlay.clone())
    });

    // Restore backup.
    restore_btn.connect_clicked({
        let state = state.clone();
        let window = window.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| on_restore_backup(state.clone(), window.clone(), toast_overlay.clone())
    });

    // Edit backup note.
    note_btn.connect_clicked({
        let state = state.clone();
        let backup_store = backup_store.clone();
        let selection_model = selection_model.clone();
        let sid = selection_changed_id.clone();
        let window = window.clone();
        let restore_btn = restore_btn.clone();
        let note_btn = note_btn.clone();
        let delete_btn = delete_btn.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| on_note_backup(state.clone(), backup_store.clone(), selection_model.clone(), sid.clone(), window.clone(), restore_btn.clone(), note_btn.clone(), delete_btn.clone(), toast_overlay.clone())
    });

    // Delete backup.
    delete_btn.connect_clicked({
        let state = state.clone();
        let backup_store = backup_store.clone();
        let selection_model = selection_model.clone();
        let sid = selection_changed_id.clone();
        let window = window.clone();
        let restore_btn = restore_btn.clone();
        let note_btn = note_btn.clone();
        let delete_btn = delete_btn.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| on_delete_backup(state.clone(), backup_store.clone(), selection_model.clone(), sid.clone(), window.clone(), restore_btn.clone(), note_btn.clone(), delete_btn.clone(), toast_overlay.clone())
    });

    // Initial render.
    refresh_backup_list(&backup_store, &selection_model, &selection_changed_id, &state, &window, &restore_btn, &note_btn, &delete_btn);

    window.present();
}

// ---------------------------------------------------------------------------
// Widget helpers
// ---------------------------------------------------------------------------

fn make_save_row(name: &str, subtitle: &str) -> ActionRow {
    let row = ActionRow::new();
    row.set_title(name);
    row.set_tooltip_text(Some(subtitle));
    row
}

/// Build a sortable ColumnViewColumn whose cells show a text label.
/// `text_fn` extracts the display string; `cmp_fn` compares two backups for sorting.
fn make_text_column<F, C>(
    title: &str,
    expand: bool,
    text_fn: F,
    cmp_fn: C,
) -> ColumnViewColumn
where
    F: Fn(&Backup) -> String + Clone + 'static,
    C: Fn(&Backup, &Backup) -> std::cmp::Ordering + 'static,
{
    let factory = SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk4::ListItem>().unwrap();
        item.set_child(Some(&Label::builder().halign(gtk4::Align::Start).build()));
    });
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<gtk4::ListItem>().unwrap();
        let backup = item.item().and_downcast::<BoxedAnyObject>().unwrap();
        let backup = backup.borrow::<Backup>();
        item.child().and_downcast::<Label>().unwrap().set_text(&text_fn(&backup));
    });

    let sorter = CustomSorter::new(move |a, b| {
        let a = a.downcast_ref::<BoxedAnyObject>().unwrap().borrow::<Backup>();
        let b = b.downcast_ref::<BoxedAnyObject>().unwrap().borrow::<Backup>();
        cmp_fn(&a, &b).into()
    });

    let col = ColumnViewColumn::new(Some(title), Some(factory));
    col.set_expand(expand);
    col.set_sorter(Some(&sorter));
    col
}

// ---------------------------------------------------------------------------
// Action handlers
// ---------------------------------------------------------------------------

fn on_add_save(
    state: Rc<RefCell<AppState>>,
    save_list: ListBox,
    window: ApplicationWindow,
    toast_overlay: ToastOverlay,
    is_folder: bool,
) {
    let dialog = gtk4::FileDialog::new();
    dialog.set_title(if is_folder { "Select Save Folder" } else { "Select Save File" });

    glib::MainContext::default().spawn_local(async move {
        let result = if is_folder {
            dialog.select_folder_future(Some(&window)).await
        } else {
            dialog.open_future(Some(&window)).await
        };

        match result {
            Ok(file) => {
                if let Some(path) = file.path() {
                    let save_file = SaveFile::new(path);
                    let name = save_file.game_name.clone();
                    let subtitle = save_file.path.display().to_string();
                    let result = state.borrow_mut().registry.add_save_file(save_file);
                    match result {
                        Ok(()) => {
                            save_list.append(&make_save_row(&name, &subtitle));
                            toast_overlay.add_toast(Toast::new("Added successfully"));
                        }
                        Err(e) => show_error(&window, &format!("Failed to add save file: {e}")),
                    }
                }
            }
            Err(e) => log::debug!("File dialog closed: {e:?}"),
        }
    });
}

fn on_edit_save(
    state: Rc<RefCell<AppState>>,
    save_list: ListBox,
    window: ApplicationWindow,
    toast_overlay: ToastOverlay,
    detail_page: NavigationPage,
) {
    let Some(row) = save_list.selected_row() else {
        show_error(&window, "No save file selected.");
        return;
    };
    let Ok(row_index) = usize::try_from(row.index()) else { return };

    let (save_id, old_name) = {
        let st = state.borrow();
        let s = st.registry.get_save_files().get(row_index).unwrap();
        (s.id.clone(), s.game_name.clone())
    };

    let entry = gtk4::Entry::builder()
        .text(&old_name)
        .margin_top(18).margin_bottom(18).margin_start(18).margin_end(18)
        .activates_default(true)
        .build();

    let dialog = libadwaita::Window::builder()
        .title("Edit Game Name")
        .modal(true)
        .transient_for(&window)
        .default_width(320)
        .default_height(140)
        .build();

    let cancel_btn = gtk4::Button::with_label("Cancel");
    let save_btn = gtk4::Button::with_label("Save");
    save_btn.add_css_class("suggested-action");

    let btn_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_box.set_halign(gtk4::Align::End);
    btn_box.set_margin_start(12);
    btn_box.set_margin_end(12);
    btn_box.set_margin_bottom(12);
    btn_box.append(&cancel_btn);
    btn_box.append(&save_btn);

    let content_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content_box.append(&entry);
    content_box.append(&btn_box);

    let toolbar_view = libadwaita::ToolbarView::builder().content(&content_box).build();
    toolbar_view.add_top_bar(&libadwaita::HeaderBar::new());
    dialog.set_content(Some(&toolbar_view));

    cancel_btn.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.close()
    });

    save_btn.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            let new_name = entry.text().to_string();
            if new_name.is_empty() { return; }
            let result = state.borrow_mut().registry.update_save_file(&save_id, new_name.clone());
            match result {
                Ok(()) => {
                    row.child().and_downcast::<ActionRow>().unwrap().set_title(&new_name);
                    detail_page.set_title(&new_name);
                    toast_overlay.add_toast(Toast::new("Name updated"));
                }
                Err(e) => show_error(&window, &format!("Failed to update name: {e}")),
            }
            dialog.close();
        }
    });

    dialog.present();
}

fn on_remove_save(
    state: Rc<RefCell<AppState>>,
    save_list: gtk4::ListBox,
    backup_store: ListStore,
    selection_model: SingleSelection,
    selection_changed_id: Rc<SignalHandlerId>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    note_btn: gtk4::Button,
    delete_btn: gtk4::Button,
    toast_overlay: ToastOverlay,
) {
    let Some(row) = save_list.selected_row() else {
        show_error(&window, "No save file selected.");
        return;
    };
    let Ok(row_index) = usize::try_from(row.index()) else { return };

    let Some(save_id) = state.borrow().registry.get_save_files().get(row_index).map(|s| s.id.clone()) else {
        show_error(&window, "Save file not found in registry.");
        return;
    };

    let dialog = libadwaita::AlertDialog::builder()
        .heading("Remove Save File")
        .body("Do you also want to delete all associated backups? This cannot be undone.")
        .build();
    dialog.add_responses(&[("cancel", "Cancel"), ("keep", "Keep Backups"), ("delete", "Delete All")]);
    dialog.set_response_appearance("delete", libadwaita::ResponseAppearance::Destructive);

    let window_c = window.clone();
    dialog.choose(Some(&window), None::<&gio::Cancellable>, move |response| {
        let window = &window_c;
        if response == "cancel" { return; }

        let delete_backups = response == "delete";
        let res = {
            let mut st = state.borrow_mut();
            if delete_backups {
                if let Err(e) = st.save_manager.delete_all_backups(&save_id) {
                    show_error(window, &format!("Failed to delete backups: {e}"));
                }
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
                refresh_backup_list(&backup_store, &selection_model, &selection_changed_id, &state, window, &restore_btn, &note_btn, &delete_btn);
                toast_overlay.add_toast(Toast::new("Game removed"));
            }
            Err(e) => show_error(window, &format!("Failed to remove save file: {e}")),
        }
    });
}

fn on_create_backup(
    state: Rc<RefCell<AppState>>,
    backup_store: ListStore,
    selection_model: SingleSelection,
    selection_changed_id: Rc<SignalHandlerId>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    note_btn: gtk4::Button,
    delete_btn: gtk4::Button,
    toast_overlay: ToastOverlay,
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
            refresh_backup_list(&backup_store, &selection_model, &selection_changed_id, &state, &window, &restore_btn, &note_btn, &delete_btn);
            toast_overlay.add_toast(Toast::new("Backup created"));
        }
        Err(e) => show_error(&window, &format!("Failed to create backup: {e}")),
    }
}

fn on_restore_backup(
    state: Rc<RefCell<AppState>>,
    window: ApplicationWindow,
    toast_overlay: ToastOverlay,
) {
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

    let dialog = libadwaita::AlertDialog::builder()
        .heading("Restore Backup?")
        .body(format!(
            "Overwrite:\n  {}\n\nwith backup:\n  {}\n\nThis cannot be undone.",
            destination.display(),
            backup.backup_path.display(),
        ))
        .build();
    dialog.add_responses(&[("cancel", "Cancel"), ("restore", "Restore")]);
    dialog.set_response_appearance("restore", libadwaita::ResponseAppearance::Destructive);

    let window_c = window.clone();
    dialog.choose(Some(&window), None::<&gio::Cancellable>, move |response| {
        if response == "restore" {
            log::info!("Restoring {:?} → {:?}", backup.backup_path, destination);
            match state.borrow().save_manager.restore_backup(&backup, &destination) {
                Ok(()) => {
                    log::info!("Restore complete");
                    toast_overlay.add_toast(Toast::new("Backup restored"));
                }
                Err(e) => show_error(&window_c, &format!("Restore failed: {e}")),
            }
        }
    });
}

fn on_note_backup(
    state: Rc<RefCell<AppState>>,
    backup_store: ListStore,
    selection_model: SingleSelection,
    selection_changed_id: Rc<SignalHandlerId>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    note_btn: gtk4::Button,
    delete_btn: gtk4::Button,
    toast_overlay: ToastOverlay,
) {
    let (backup_name, old_note) = {
        let st = state.borrow();
        let Some(backup) = &st.selected_backup else {
            show_error(&window, "No backup selected.");
            return;
        };
        (
            backup.backup_path.file_name().unwrap().to_string_lossy().to_string(),
            backup.note.clone().unwrap_or_default(),
        )
    };

    let entry = gtk4::Entry::builder()
        .text(&old_note)
        .margin_top(18).margin_bottom(18).margin_start(18).margin_end(18)
        .activates_default(true)
        .build();

    let dialog = libadwaita::Window::builder()
        .title("Edit Note")
        .modal(true)
        .transient_for(&window)
        .default_width(320)
        .default_height(140)
        .build();

    let cancel_btn = gtk4::Button::with_label("Cancel");
    let save_btn = gtk4::Button::with_label("Save");
    save_btn.add_css_class("suggested-action");

    let btn_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_box.set_halign(gtk4::Align::End);
    btn_box.set_margin_start(12);
    btn_box.set_margin_end(12);
    btn_box.set_margin_bottom(12);
    btn_box.append(&cancel_btn);
    btn_box.append(&save_btn);

    let content_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content_box.append(&entry);
    content_box.append(&btn_box);

    let toolbar_view = libadwaita::ToolbarView::builder().content(&content_box).build();
    toolbar_view.add_top_bar(&libadwaita::HeaderBar::new());
    dialog.set_content(Some(&toolbar_view));

    cancel_btn.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.close()
    });

    save_btn.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            let new_note = entry.text().to_string();
            let note_opt = (!new_note.trim().is_empty()).then(|| new_note.clone());
            {
                let mut st = state.borrow_mut();
                st.save_manager.set_note(&backup_name, new_note);
                if let Some(backup) = &mut st.selected_backup {
                    backup.note = note_opt;
                }
            }
            refresh_backup_list(&backup_store, &selection_model, &selection_changed_id, &state, &window, &restore_btn, &note_btn, &delete_btn);
            toast_overlay.add_toast(Toast::new("Note saved"));
            dialog.close();
        }
    });

    dialog.present();
}

fn on_delete_backup(
    state: Rc<RefCell<AppState>>,
    backup_store: ListStore,
    selection_model: SingleSelection,
    selection_changed_id: Rc<SignalHandlerId>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    note_btn: gtk4::Button,
    delete_btn: gtk4::Button,
    toast_overlay: ToastOverlay,
) {
    log::debug!("Delete Backup clicked");

    let backup_path = {
        let st = state.borrow();
        let Some(backup) = &st.selected_backup else {
            show_error(&window, "No backup selected.");
            return;
        };
        backup.backup_path.clone()
    };

    log::info!("Deleting: {:?}", backup_path);
    match crate::util::remove_recursive(&backup_path) {
        Ok(()) => {
            log::info!("Deleted");
            state.borrow_mut().selected_backup = None;
            refresh_backup_list(&backup_store, &selection_model, &selection_changed_id, &state, &window, &restore_btn, &note_btn, &delete_btn);
            toast_overlay.add_toast(Toast::new("Backup deleted"));
        }
        Err(e) => show_error(&window, &format!("Failed to delete backup: {e}")),
    }
}
