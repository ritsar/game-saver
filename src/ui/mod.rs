pub mod detail;
pub mod sidebar;

pub use sidebar::make_save_row;

use std::cell::RefCell;
use std::rc::Rc;

use gio::ListStore;
use glib::signal::SignalHandlerId;
use glib::BoxedAnyObject;
use gtk4::prelude::*;
use gtk4::SingleSelection;
use libadwaita::prelude::*;
use libadwaita::{Application, ApplicationWindow, NavigationSplitView, ToastOverlay};

use crate::actions::*;
use crate::state::AppState;

pub fn show_error(window: &ApplicationWindow, message: &str) {
    log::error!("{message}");
    let dialog = libadwaita::AlertDialog::builder()
        .heading("Error")
        .body(message)
        .build();
    dialog.add_response("ok", "OK");
    dialog.choose(Some(window), None::<&gio::Cancellable>, |_| {});
}

pub fn refresh_backup_list(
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
            st.registry
                .get_save_files()
                .get(idx)
                .map(|sf| (sf.id.clone(), sf.game_name.clone()))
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

        log::debug!(
            "refresh_backup_list: {} backup(s) for {:?}",
            backups.len(),
            game_name
        );

        state.borrow_mut().current_backups = backups.clone();
        for backup in backups {
            backup_store.append(&BoxedAnyObject::new(backup));
        }
    }

    selection_model.unblock_signal(selection_changed_id);
}

pub fn build_ui(app: &Application) {
    log::debug!("build_ui");
    let state: Rc<RefCell<AppState>> = Rc::new(RefCell::new(AppState::new()));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Game Saver")
        .default_width(960)
        .default_height(640)
        .build();

    // -------------------------------------------------------------------
    // CSS
    // -------------------------------------------------------------------
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(
        "
        .transparent-bg {
            background-color: transparent;
            background-image: none;
        }

        .transparent-bg > row:not(:selected) {
            background-color: transparent;
            background-image: none;
        }

        toast {
            border-radius: 5px;
            padding: 5px 0 5px 10px;
            margin: 10px 0;
            box-shadow: 0 2px 5px rgba(0, 0, 0, 0.2);
        }
    ",
    );
    gtk4::style_context_add_provider_for_display(
        &gtk4::gdk::Display::default().unwrap(),
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_USER,
    );

    // -------------------------------------------------------------------
    // Sidebar
    // -------------------------------------------------------------------
    let save_names: Vec<(String, String)> = {
        let st = state.borrow();
        st.registry
            .get_save_files()
            .iter()
            .map(|sf| (sf.game_name.clone(), sf.path.display().to_string()))
            .collect()
    };
    let name_refs: Vec<(&str, &str)> = save_names
        .iter()
        .map(|(n, s)| (n.as_str(), s.as_str()))
        .collect();

    let (save_list, sidebar_page) = sidebar::build_sidebar(&name_refs);
    let sb = sidebar::sidebar_buttons(&sidebar_page);

    // -------------------------------------------------------------------
    // Detail panel
    // -------------------------------------------------------------------
    let detail = detail::build_detail(state.clone());
    let sid = detail.selection_changed_id.clone();

    // -------------------------------------------------------------------
    // Split view + toast overlay
    // -------------------------------------------------------------------
    let split_view = NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&detail.page)
        .min_sidebar_width(240.0)
        .max_sidebar_width(300.0)
        .build();

    let toast_overlay = ToastOverlay::new();
    toast_overlay.set_child(Some(&split_view));
    window.set_content(Some(&toast_overlay));

    // -------------------------------------------------------------------
    // Wire signals
    // -------------------------------------------------------------------

    // Sidebar selection → refresh backup list.
    save_list.connect_row_selected({
        let state = state.clone();
        let backup_store = detail.backup_store.clone();
        let selection_model = detail.selection_model.clone();
        let sid = sid.clone();
        let edit_btn = sb.edit.clone();
        let remove_btn = sb.remove.clone();
        let backup_btn = detail.backup_btn.clone();
        let window = window.clone();
        let restore_btn = detail.restore_btn.clone();
        let note_btn = detail.note_btn.clone();
        let delete_btn = detail.delete_btn.clone();
        let detail_page = detail.page.clone();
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
                    .and_then(|idx| {
                        st.registry
                            .get_save_files()
                            .get(idx)
                            .map(|sf| sf.game_name.clone())
                    })
                    .unwrap_or_else(|| "Backups".to_string())
            } else {
                "Backups".to_string()
            };
            detail_page.set_title(&title);
            refresh_backup_list(
                &backup_store,
                &selection_model,
                &sid,
                &state,
                &window,
                &restore_btn,
                &note_btn,
                &delete_btn,
            );
        }
    });

    sb.add_file.connect_clicked({
        let state = state.clone();
        let save_list = save_list.clone();
        let window = window.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| {
            on_add_save(
                state.clone(),
                save_list.clone(),
                window.clone(),
                toast_overlay.clone(),
                false,
            )
        }
    });

    sb.add_folder.connect_clicked({
        let state = state.clone();
        let save_list = save_list.clone();
        let window = window.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| {
            on_add_save(
                state.clone(),
                save_list.clone(),
                window.clone(),
                toast_overlay.clone(),
                true,
            )
        }
    });

    sb.edit.connect_clicked({
        let state = state.clone();
        let save_list = save_list.clone();
        let window = window.clone();
        let toast_overlay = toast_overlay.clone();
        let detail_page = detail.page.clone();
        move |_| {
            on_edit_save(
                state.clone(),
                save_list.clone(),
                window.clone(),
                toast_overlay.clone(),
                detail_page.clone(),
            )
        }
    });

    sb.remove.connect_clicked({
        let state = state.clone();
        let save_list = save_list.clone();
        let backup_store = detail.backup_store.clone();
        let selection_model = detail.selection_model.clone();
        let sid = sid.clone();
        let window = window.clone();
        let restore_btn = detail.restore_btn.clone();
        let note_btn = detail.note_btn.clone();
        let delete_btn = detail.delete_btn.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| {
            on_remove_save(
                state.clone(),
                save_list.clone(),
                backup_store.clone(),
                selection_model.clone(),
                sid.clone(),
                window.clone(),
                restore_btn.clone(),
                note_btn.clone(),
                delete_btn.clone(),
                toast_overlay.clone(),
            )
        }
    });

    detail.backup_btn.connect_clicked({
        let state = state.clone();
        let backup_store = detail.backup_store.clone();
        let selection_model = detail.selection_model.clone();
        let sid = sid.clone();
        let window = window.clone();
        let restore_btn = detail.restore_btn.clone();
        let note_btn = detail.note_btn.clone();
        let delete_btn = detail.delete_btn.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| {
            on_create_backup(
                state.clone(),
                backup_store.clone(),
                selection_model.clone(),
                sid.clone(),
                window.clone(),
                restore_btn.clone(),
                note_btn.clone(),
                delete_btn.clone(),
                toast_overlay.clone(),
            )
        }
    });

    detail.restore_btn.connect_clicked({
        let state = state.clone();
        let window = window.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| on_restore_backup(state.clone(), window.clone(), toast_overlay.clone())
    });

    detail.note_btn.connect_clicked({
        let state = state.clone();
        let backup_store = detail.backup_store.clone();
        let selection_model = detail.selection_model.clone();
        let sid = sid.clone();
        let window = window.clone();
        let restore_btn = detail.restore_btn.clone();
        let note_btn = detail.note_btn.clone();
        let delete_btn = detail.delete_btn.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| {
            on_note_backup(
                state.clone(),
                backup_store.clone(),
                selection_model.clone(),
                sid.clone(),
                window.clone(),
                restore_btn.clone(),
                note_btn.clone(),
                delete_btn.clone(),
                toast_overlay.clone(),
            )
        }
    });

    detail.delete_btn.connect_clicked({
        let state = state.clone();
        let backup_store = detail.backup_store.clone();
        let selection_model = detail.selection_model.clone();
        let sid = sid.clone();
        let window = window.clone();
        let restore_btn = detail.restore_btn.clone();
        let note_btn = detail.note_btn.clone();
        let delete_btn = detail.delete_btn.clone();
        let toast_overlay = toast_overlay.clone();
        move |_| {
            on_delete_backup(
                state.clone(),
                backup_store.clone(),
                selection_model.clone(),
                sid.clone(),
                window.clone(),
                restore_btn.clone(),
                note_btn.clone(),
                delete_btn.clone(),
                toast_overlay.clone(),
            )
        }
    });

    // Initial render.
    refresh_backup_list(
        &detail.backup_store,
        &detail.selection_model,
        &sid,
        &state,
        &window,
        &detail.restore_btn,
        &detail.note_btn,
        &detail.delete_btn,
    );

    window.present();
}
