use gtk4::prelude::*;
use gtk4::{
    ColumnView, ColumnViewColumn, CustomSorter, Label, Orientation, ScrolledWindow, SingleSelection, SortListModel,
    SignalListItemFactory, ListBox, SelectionMode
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
// Takes the Rc so it can do its own scoped borrows around every GTK call
// that may fire signals. The backup list's row-selected handler is blocked
// for the duration to prevent re-entrant borrows.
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
    // Block the selection-changed signal so that removing items
    // cannot re-enter this code or any borrow that the caller holds.
    selection_model.block_signal(selection_changed_id);
    state.borrow_mut().selected_backup = None;
    restore_btn.set_sensitive(false);
    note_btn.set_sensitive(false);
    delete_btn.set_sensitive(false);

    backup_store.remove_all();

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
    // Left panel: save file list
    // -----------------------------------------------------------------------

    let save_list = ListBox::new();
    save_list.set_selection_mode(SelectionMode::Single);
    save_list.add_css_class("navigation-sidebar");
    save_list.add_css_class("transparent-bg");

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
        .css_classes(["sidebar-bg-override"])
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

    let btn_box = gtk4::Box::new(Orientation::Horizontal, 0);
    btn_box.set_margin_top(6);
    btn_box.set_margin_bottom(6);
    btn_box.set_margin_start(6);
    btn_box.set_margin_end(6);
    btn_box.set_spacing(4);
    btn_box.append(&add_file_btn);
    btn_box.append(&add_folder_btn);
    btn_box.append(&edit_btn);
    btn_box.append(&remove_btn);

    let sidebar_box = gtk4::Box::new(Orientation::Vertical, 0);
    sidebar_box.add_css_class("sidebar-bg-override");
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
    let selection_model = SingleSelection::new(Some(sort_model));
    selection_model.set_autoselect(false);
    selection_model.set_can_unselect(true);

    let backup_list = ColumnView::new(Some(selection_model.clone()));
    backup_list.add_css_class("boxed-list");

    // Factory: Date Column
    let date_factory = SignalListItemFactory::new();
    date_factory.connect_setup(|_, list_item| {
        let list_item = list_item.downcast_ref::<gtk4::ListItem>().unwrap();
        let label = Label::builder().halign(gtk4::Align::Start).build();
        list_item.set_child(Some(&label));
    });
    date_factory.connect_bind(|_, list_item| {
        let list_item = list_item.downcast_ref::<gtk4::ListItem>().unwrap();
        let boxed = list_item.item().and_downcast::<BoxedAnyObject>().unwrap();
        let backup = boxed.borrow::<Backup>();
        let label = list_item.child().and_downcast::<Label>().unwrap();
        label.set_text(&backup.display_time());
    });
    let date_col = ColumnViewColumn::new(Some("Date"), Some(date_factory));
    date_col.set_expand(true);
    let date_sorter = CustomSorter::new(|obj1, obj2| {
        let b1 = obj1.downcast_ref::<BoxedAnyObject>().unwrap().borrow::<Backup>();
        let b2 = obj2.downcast_ref::<BoxedAnyObject>().unwrap().borrow::<Backup>();
        b1.created_at.cmp(&b2.created_at).into()
    });
    date_col.set_sorter(Some(&date_sorter));
    backup_list.append_column(&date_col);

    // Factory: Name Column
    let name_factory = SignalListItemFactory::new();
    name_factory.connect_setup(|_, list_item| {
        let list_item = list_item.downcast_ref::<gtk4::ListItem>().unwrap();
        let label = Label::builder().halign(gtk4::Align::Start).build();
        list_item.set_child(Some(&label));
    });
    name_factory.connect_bind(|_, list_item| {
        let list_item = list_item.downcast_ref::<gtk4::ListItem>().unwrap();
        let boxed = list_item.item().and_downcast::<BoxedAnyObject>().unwrap();
        let backup = boxed.borrow::<Backup>();
        let label = list_item.child().and_downcast::<Label>().unwrap();
        label.set_text(&backup.original_name());
    });
    let name_col = ColumnViewColumn::new(Some("File Name"), Some(name_factory));
    name_col.set_expand(true);
    let name_sorter = CustomSorter::new(|obj1, obj2| {
        let b1 = obj1.downcast_ref::<BoxedAnyObject>().unwrap().borrow::<Backup>();
        let b2 = obj2.downcast_ref::<BoxedAnyObject>().unwrap().borrow::<Backup>();
        b1.original_name().cmp(&b2.original_name()).into()
    });
    name_col.set_sorter(Some(&name_sorter));
    backup_list.append_column(&name_col);

    // Factory: Note Column
    let note_factory = SignalListItemFactory::new();
    note_factory.connect_setup(|_, list_item| {
        let list_item = list_item.downcast_ref::<gtk4::ListItem>().unwrap();
        let label = Label::builder().halign(gtk4::Align::Start).build();
        list_item.set_child(Some(&label));
    });
    note_factory.connect_bind(|_, list_item| {
        let list_item = list_item.downcast_ref::<gtk4::ListItem>().unwrap();
        let boxed = list_item.item().and_downcast::<BoxedAnyObject>().unwrap();
        let backup = boxed.borrow::<Backup>();
        let label = list_item.child().and_downcast::<Label>().unwrap();
        label.set_text(backup.note.as_deref().unwrap_or(""));
    });
    let note_col = ColumnViewColumn::new(Some("Note"), Some(note_factory));
    note_col.set_expand(true);
    let note_sorter = CustomSorter::new(|obj1, obj2| {
        let b1 = obj1.downcast_ref::<BoxedAnyObject>().unwrap().borrow::<Backup>();
        let b2 = obj2.downcast_ref::<BoxedAnyObject>().unwrap().borrow::<Backup>();
        let n1 = b1.note.as_deref().unwrap_or("");
        let n2 = b2.note.as_deref().unwrap_or("");
        n1.cmp(n2).into()
    });
    note_col.set_sorter(Some(&note_sorter));
    backup_list.append_column(&note_col);

    // Set sorting model
    let list_model = backup_list.model().unwrap();
    let single_sel = list_model.downcast_ref::<SingleSelection>().unwrap();
    let sort_mod = single_sel.model().unwrap().downcast::<SortListModel>().unwrap();
    sort_mod.set_sorter(backup_list.sorter().as_ref());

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

    let note_btn = gtk4::Button::builder()
        .label("Note")
        .tooltip_text("Add or edit a note for the selected backup")
        .build();
    note_btn.set_sensitive(false);

    let delete_btn = gtk4::Button::builder()
        .label("Delete")
        .tooltip_text("Delete selected backup")
        .build();
    delete_btn.add_css_class("destructive-action");
    delete_btn.set_sensitive(false);

    // Connect selection-changed and keep the handler ID for blocking.
    let state_backup_sel = state.clone();
    let selection_changed_id: Rc<RefCell<Option<SignalHandlerId>>> = Rc::new(RefCell::new(None));
    let selection_changed_id_clone = selection_changed_id.clone();

    let handler_id = selection_model.connect_selection_changed({
        let restore_btn = restore_btn.clone();
        let note_btn = note_btn.clone();
        let delete_btn = delete_btn.clone();
        move |model, _, _| {
            log::debug!("Backup selection changed: {:?}", model.selected());
            let mut st = state_backup_sel.borrow_mut();
            let idx = model.selected() as usize;
            if idx < st.current_backups.len() {
                st.selected_backup = Some(st.current_backups[idx].clone());
                restore_btn.set_sensitive(true);
                note_btn.set_sensitive(true);
                delete_btn.set_sensitive(true);
            } else {
                st.selected_backup = None;
                restore_btn.set_sensitive(false);
                note_btn.set_sensitive(false);
                delete_btn.set_sensitive(false);
            }
        }
    });
    *selection_changed_id.borrow_mut() = Some(handler_id);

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

    let detail_header = HeaderBar::new();

    let detail_toolbar = ToolbarView::builder().content(&detail_box).build();
    detail_toolbar.add_top_bar(&detail_header);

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

    let toast_overlay = ToastOverlay::new();
    toast_overlay.set_child(Some(&split_view));

    window.set_content(Some(&toast_overlay));

    // -----------------------------------------------------------------------
    // Wire up signals
    // -----------------------------------------------------------------------

    // Sidebar selection → refresh backup list.
    {
        let state_s = state.clone();
        let backup_store_s = backup_store.clone();
        let selection_model_s = selection_model.clone();
        let rsid = selection_changed_id_clone.clone();
        let edit_btn_s = edit_btn.clone();
        let remove_btn_s = remove_btn.clone();
        let backup_btn_s = backup_btn.clone();
        let window_s = window.clone();
        let restore_btn_s = restore_btn.clone();
        let note_btn_s = note_btn.clone();
        let delete_btn_s = delete_btn.clone();
        let detail_page_s = detail_page.clone();
        save_list.connect_row_selected(move |_, row: Option<&gtk4::ListBoxRow>| {
            log::debug!("Save row selected: {:?}", row.map(|r| r.index()));
            {
                let mut st = state_s.borrow_mut();
                st.selected_save = row.and_then(|r| r.index().try_into().ok());
                st.selected_backup = None;
            }
            if row.is_some() {
                edit_btn_s.set_sensitive(true);
                remove_btn_s.set_sensitive(true);
                backup_btn_s.set_sensitive(true);
                // Update the detail page title to the selected game name.
                let game_name = {
                    let st = state_s.borrow();
                    st.selected_save
                        .and_then(|idx| st.registry.get_save_files().get(idx).map(|sf| sf.game_name.clone()))
                };
                detail_page_s.set_title(game_name.as_deref().unwrap_or("Backups"));
            } else {
                edit_btn_s.set_sensitive(false);
                remove_btn_s.set_sensitive(false);
                backup_btn_s.set_sensitive(false);
                detail_page_s.set_title("Backups");
            }
            if let Some(id) = rsid.borrow().as_ref() {
                refresh_backup_list(&backup_store_s, &selection_model_s, id, &state_s, &window_s, &restore_btn_s, &note_btn_s, &delete_btn_s);
            }
        });
    }

    // Add save file.
    {
        let state_a = state.clone();
        let save_list_a = save_list.clone();
        let window_a = window.clone();
        let toast_overlay_a = toast_overlay.clone();
        add_file_btn.connect_clicked(move |_| {
            on_add_save(state_a.clone(), save_list_a.clone(), window_a.clone(), toast_overlay_a.clone(), false);
        });
    }

    // Add save folder.
    {
        let state_a = state.clone();
        let save_list_a = save_list.clone();
        let window_a = window.clone();
        let toast_overlay_a = toast_overlay.clone();
        add_folder_btn.connect_clicked(move |_| {
            on_add_save(state_a.clone(), save_list_a.clone(), window_a.clone(), toast_overlay_a.clone(), true);
        });
    }

    // Edit save file.
    {
        let state_e = state.clone();
        let save_list_e = save_list.clone();
        let window_e = window.clone();
        let toast_overlay_e = toast_overlay.clone();
        let detail_page_e = detail_page.clone();
        edit_btn.connect_clicked(move |_| {
            on_edit_save(state_e.clone(), save_list_e.clone(), window_e.clone(), toast_overlay_e.clone(), detail_page_e.clone());
        });
    }

    // Remove save file.
    {
        let state_r = state.clone();
        let save_list_r = save_list.clone();
        let backup_store_r = backup_store.clone();
        let selection_model_r = selection_model.clone();
        let rsid = selection_changed_id_clone.clone();
        let window_r = window.clone();
        let restore_btn_r = restore_btn.clone();
        let note_btn_r = note_btn.clone();
        let delete_btn_r = delete_btn.clone();
        let toast_overlay_r = toast_overlay.clone();
        remove_btn.connect_clicked(move |_| {
            on_remove_save(
                state_r.clone(),
                save_list_r.clone(),
                backup_store_r.clone(),
                selection_model_r.clone(),
                rsid.clone(),
                window_r.clone(),
                restore_btn_r.clone(),
                note_btn_r.clone(),
                delete_btn_r.clone(),
                toast_overlay_r.clone(),
            );
        });
    }

    // Create backup.
    {
        let state_b = state.clone();
        let backup_store_b = backup_store.clone();
        let selection_model_b = selection_model.clone();
        let rsid = selection_changed_id_clone.clone();
        let window_b = window.clone();
        let restore_btn_b = restore_btn.clone();
        let note_btn_b = note_btn.clone();
        let delete_btn_b = delete_btn.clone();
        let toast_overlay_b = toast_overlay.clone();
        backup_btn.connect_clicked(move |_| {
            on_create_backup(
                state_b.clone(),
                backup_store_b.clone(),
                selection_model_b.clone(),
                rsid.clone(),
                window_b.clone(),
                restore_btn_b.clone(),
                note_btn_b.clone(),
                delete_btn_b.clone(),
                toast_overlay_b.clone(),
            );
        });
    }

    // Restore backup.
    {
        let state_rs = state.clone();
        let window_rs = window.clone();
        let toast_overlay_rs = toast_overlay.clone();
        restore_btn.connect_clicked(move |_| {
            on_restore_backup(state_rs.clone(), window_rs.clone(), toast_overlay_rs.clone());
        });
    }

    // Edit backup note.
    {
        let state_n = state.clone();
        let backup_store_n = backup_store.clone();
        let selection_model_n = selection_model.clone();
        let rsid = selection_changed_id_clone.clone();
        let window_n = window.clone();
        let restore_btn_n = restore_btn.clone();
        let note_btn_n = note_btn.clone();
        let delete_btn_n = delete_btn.clone();
        let toast_overlay_n = toast_overlay.clone();
        note_btn.connect_clicked(move |_| {
            on_note_backup(
                state_n.clone(),
                backup_store_n.clone(),
                selection_model_n.clone(),
                rsid.clone(),
                window_n.clone(),
                restore_btn_n.clone(),
                note_btn_n.clone(),
                delete_btn_n.clone(),
                toast_overlay_n.clone(),
            );
        });
    }

    // Delete backup.
    {
        let state_d = state.clone();
        let backup_store_d = backup_store.clone();
        let selection_model_d = selection_model.clone();
        let rsid = selection_changed_id_clone.clone();
        let window_d = window.clone();
        let restore_btn_d = restore_btn.clone();
        let note_btn_d = note_btn.clone();
        let delete_btn_d = delete_btn.clone();
        let toast_overlay_d = toast_overlay.clone();
        delete_btn.connect_clicked(move |_| {
            on_delete_backup(
                state_d.clone(),
                backup_store_d.clone(),
                selection_model_d.clone(),
                rsid.clone(),
                window_d.clone(),
                restore_btn_d.clone(),
                note_btn_d.clone(),
                delete_btn_d.clone(),
                toast_overlay_d.clone(),
            );
        });
    }

    // Initial render.
    if let Some(id) = selection_changed_id.borrow().as_ref() {
        refresh_backup_list(&backup_store, &selection_model, id, &state, &window, &restore_btn, &note_btn, &delete_btn);
    }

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

                    let result = {
                        let mut st = state.borrow_mut();
                        st.registry.add_save_file(save_file)
                    };

                    match result {
                        Ok(()) => {
                            save_list.append(&make_save_row(&name, &subtitle));
                            toast_overlay.add_toast(Toast::new("Added successfully"));
                        },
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
    let selected_row = save_list.selected_row();
    let Some(row) = selected_row else {
        show_error(&window, "No save file selected.");
        return;
    };
    let row_index: usize = match row.index().try_into() {
        Ok(i) => i,
        Err(_) => return,
    };

    let (save_id, old_name) = {
        let st = state.borrow();
        let s = st.registry.get_save_files().get(row_index).unwrap();
        (s.id.clone(), s.game_name.clone())
    };

    let entry = gtk4::Entry::builder()
        .text(&old_name)
        .margin_top(18)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .activates_default(true)
        .build();

    let dialog = libadwaita::Window::builder()
        .title("Edit Game Name")
        .modal(true)
        .transient_for(&window)
        .default_width(320)
        .default_height(140)
        .build();

    let content_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    
    content_box.append(&entry);

    let btn_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_box.set_halign(gtk4::Align::End);
    btn_box.set_margin_start(12);
    btn_box.set_margin_end(12);
    btn_box.set_margin_bottom(12);
    let cancel_btn = gtk4::Button::with_label("Cancel");
    let save_btn = gtk4::Button::with_label("Save");
    save_btn.add_css_class("suggested-action");
    btn_box.append(&cancel_btn);
    btn_box.append(&save_btn);

    content_box.append(&btn_box);
    
    let toolbar_view = libadwaita::ToolbarView::builder()
        .content(&content_box)
        .build();
    toolbar_view.add_top_bar(&libadwaita::HeaderBar::new());

    dialog.set_content(Some(&toolbar_view));

    let dialog_clone = dialog.clone();
    cancel_btn.connect_clicked(move |_| {
        dialog_clone.close();
    });

    let window_clone = window.clone();
    let dialog_clone2 = dialog.clone();
    save_btn.connect_clicked(move |_| {
        let new_name = entry.text().to_string();
        if new_name.is_empty() {
            return;
        }

        let update_res = {
            let mut st = state.borrow_mut();
            st.registry.update_save_file(&save_id, new_name.clone())
        };

        match update_res {
            Ok(()) => {
                let action_row = row.child().and_downcast::<libadwaita::ActionRow>().unwrap();
                action_row.set_title(&new_name);
                detail_page.set_title(&new_name);
                toast_overlay.add_toast(libadwaita::Toast::new("Name updated"));
            }
            Err(e) => show_error(&window_clone, &format!("Failed to update name: {}", e)),
        }
        dialog_clone2.close();
    });

    dialog.present();
}

fn on_remove_save(
    state: Rc<RefCell<AppState>>,
    save_list: gtk4::ListBox,
    backup_store: ListStore,
    selection_model: SingleSelection,
    selection_changed_id: Rc<RefCell<Option<SignalHandlerId>>>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    note_btn: gtk4::Button,
    delete_btn: gtk4::Button,
    toast_overlay: ToastOverlay,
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

    let dialog = libadwaita::AlertDialog::builder()
        .heading("Remove Save File")
        .body("Do you also want to delete all associated backups? This cannot be undone.")
        .build();
    dialog.add_responses(&[("cancel", "Cancel"), ("keep", "Keep Backups"), ("delete", "Delete All")]);
    dialog.set_response_appearance("delete", libadwaita::ResponseAppearance::Destructive);

    let window_clone = window.clone();
    dialog.choose(Some(&window), None::<&gio::Cancellable>, move |response| {
        if response == "cancel" {
            return; // Cancel
        }

        let delete_backups = response == "delete";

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
                if let Some(id) = selection_changed_id.borrow().as_ref() {
                    refresh_backup_list(&backup_store, &selection_model, id, &state, &window_clone, &restore_btn, &note_btn, &delete_btn);
                }
                toast_overlay.add_toast(Toast::new("Game removed"));
            }
            Err(e) => show_error(&window_clone, &format!("Failed to remove save file: {e}")),
        }
    });
}

fn on_create_backup(
    state: Rc<RefCell<AppState>>,
    backup_store: ListStore,
    selection_model: SingleSelection,
    selection_changed_id: Rc<RefCell<Option<SignalHandlerId>>>,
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
            if let Some(id) = selection_changed_id.borrow().as_ref() {
                refresh_backup_list(&backup_store, &selection_model, id, &state, &window, &restore_btn, &note_btn, &delete_btn);
            }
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

    let window_clone = window.clone();
    let save_manager = SaveManager::new();
    dialog.choose(Some(&window), None::<&gio::Cancellable>, move |response| {
        if response == "restore" {
            log::info!("Restoring {:?} → {:?}", backup.backup_path, destination);
            match save_manager.restore_backup(&backup, &destination) {
                Ok(()) => {
                    log::info!("Restore complete");
                    toast_overlay.add_toast(Toast::new("Backup restored"));
                }
                Err(e) => show_error(&window_clone, &format!("Restore failed: {e}")),
            }
        }
    });
}

fn on_note_backup(
    state: Rc<RefCell<AppState>>,
    backup_store: ListStore,
    selection_model: SingleSelection,
    selection_changed_id: Rc<RefCell<Option<SignalHandlerId>>>,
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
        .margin_top(18)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .activates_default(true)
        .build();

    let dialog = libadwaita::Window::builder()
        .title("Edit Note")
        .modal(true)
        .transient_for(&window)
        .default_width(320)
        .default_height(140)
        .build();

    let content_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    
    content_box.append(&entry);

    let btn_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_box.set_halign(gtk4::Align::End);
    btn_box.set_margin_start(12);
    btn_box.set_margin_end(12);
    btn_box.set_margin_bottom(12);
    let cancel_btn = gtk4::Button::with_label("Cancel");
    let save_btn = gtk4::Button::with_label("Save");
    save_btn.add_css_class("suggested-action");
    btn_box.append(&cancel_btn);
    btn_box.append(&save_btn);

    content_box.append(&btn_box);

    let toolbar_view = libadwaita::ToolbarView::builder()
        .content(&content_box)
        .build();
    toolbar_view.add_top_bar(&libadwaita::HeaderBar::new());

    dialog.set_content(Some(&toolbar_view));

    let dialog_clone = dialog.clone();
    cancel_btn.connect_clicked(move |_| {
        dialog_clone.close();
    });

    let window_clone = window.clone();
    let dialog_clone2 = dialog.clone();
    save_btn.connect_clicked(move |_| {
        let new_note = entry.text().to_string();
        let note_val = if new_note.trim().is_empty() {
            None
        } else {
            Some(new_note.clone())
        };

        {
            let mut st = state.borrow_mut();
            st.save_manager.set_note(&backup_name, new_note);
            if let Some(backup) = &mut st.selected_backup {
                backup.note = note_val;
            }
        }

        if let Some(id) = selection_changed_id.borrow().as_ref() {
            refresh_backup_list(&backup_store, &selection_model, id, &state, &window_clone, &restore_btn, &note_btn, &delete_btn);
        }
        toast_overlay.add_toast(libadwaita::Toast::new("Note saved"));
        dialog_clone2.close();
    });

    dialog.present();
}

fn on_delete_backup(
    state: Rc<RefCell<AppState>>,
    backup_store: ListStore,
    selection_model: SingleSelection,
    selection_changed_id: Rc<RefCell<Option<SignalHandlerId>>>,
    window: ApplicationWindow,
    restore_btn: gtk4::Button,
    note_btn: gtk4::Button,
    delete_btn: gtk4::Button,
    toast_overlay: ToastOverlay,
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
    match crate::util::remove_recursive(&backup_path) {
        Ok(()) => {
            log::info!("Deleted");
            state.borrow_mut().selected_backup = None;
            if let Some(id) = selection_changed_id.borrow().as_ref() {
                refresh_backup_list(&backup_store, &selection_model, id, &state, &window, &restore_btn, &note_btn, &delete_btn);
            }
            toast_overlay.add_toast(Toast::new("Backup deleted"));
        }
        Err(e) => show_error(&window, &format!("Failed to delete backup: {e}")),
    }
}
