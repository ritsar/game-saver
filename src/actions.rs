use std::cell::RefCell;
use std::rc::Rc;

use gio::ListStore;
use glib::signal::SignalHandlerId;
use gtk4::prelude::*;
use gtk4::{ListBox, SingleSelection};
use libadwaita::prelude::*;
use libadwaita::{ApplicationWindow, NavigationPage, Toast, ToastOverlay};

use crate::models::SaveFile;
use crate::state::AppState;
use crate::ui::{make_save_row, refresh_backup_list, show_error};

pub fn on_add_save(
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

pub fn on_edit_save(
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
                    row.child().and_downcast::<libadwaita::ActionRow>().unwrap().set_title(&new_name);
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

pub fn on_remove_save(
    state: Rc<RefCell<AppState>>,
    save_list: ListBox,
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

pub fn on_create_backup(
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

pub fn on_restore_backup(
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

    let label = gtk4::Label::builder()
        .label(format!(
            "Overwrite:\n  {}\n\nwith backup:\n  {}\n\nThis cannot be undone.",
            destination.display(),
            backup.backup_path.display(),
        ))
        .margin_top(18).margin_bottom(18).margin_start(18).margin_end(18)
        .wrap(true)
        .xalign(0.0)
        .build();

    let dialog = libadwaita::Window::builder()
        .title("Restore Backup")
        .modal(true)
        .transient_for(&window)
        .default_width(360)
        .default_height(200)
        .build();

    let cancel_btn = gtk4::Button::with_label("Cancel");
    let restore_btn = gtk4::Button::with_label("Restore");
    restore_btn.add_css_class("destructive-action");

    let btn_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_box.set_halign(gtk4::Align::End);
    btn_box.set_margin_start(12);
    btn_box.set_margin_end(12);
    btn_box.set_margin_bottom(12);
    btn_box.append(&cancel_btn);
    btn_box.append(&restore_btn);

    let content_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content_box.append(&label);
    content_box.append(&btn_box);

    let toolbar_view = libadwaita::ToolbarView::builder().content(&content_box).build();
    toolbar_view.add_top_bar(&libadwaita::HeaderBar::new());
    dialog.set_content(Some(&toolbar_view));

    cancel_btn.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.close()
    });

    let window_c = window.clone();
    restore_btn.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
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

    dialog.present();
}

pub fn on_note_backup(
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

pub fn on_delete_backup(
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

    let backup = {
        let st = state.borrow();
        let Some(backup) = &st.selected_backup else {
            show_error(&window, "No backup selected.");
            return;
        };
        backup.clone()
    };

    let label = gtk4::Label::builder()
        .label(format!(
            "Delete backup:\n  {}\n\nThis cannot be undone.",
            backup.backup_path.file_name().unwrap_or_default().to_string_lossy(),
        ))
        .margin_top(18).margin_bottom(18).margin_start(18).margin_end(18)
        .wrap(true)
        .xalign(0.0)
        .build();

    let dialog = libadwaita::Window::builder()
        .title("Delete Backup")
        .modal(true)
        .transient_for(&window)
        .default_width(360)
        .default_height(160)
        .build();

    let cancel_btn = gtk4::Button::with_label("Cancel");
    let confirm_btn = gtk4::Button::with_label("Delete");
    confirm_btn.add_css_class("destructive-action");

    let btn_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_box.set_halign(gtk4::Align::End);
    btn_box.set_margin_start(12);
    btn_box.set_margin_end(12);
    btn_box.set_margin_bottom(12);
    btn_box.append(&cancel_btn);
    btn_box.append(&confirm_btn);

    let content_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content_box.append(&label);
    content_box.append(&btn_box);

    let toolbar_view = libadwaita::ToolbarView::builder().content(&content_box).build();
    toolbar_view.add_top_bar(&libadwaita::HeaderBar::new());
    dialog.set_content(Some(&toolbar_view));

    cancel_btn.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.close()
    });

    let window_c = window.clone();
    confirm_btn.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
            log::info!("Deleting: {:?}", backup.backup_path);
            let result = state.borrow().save_manager.delete_backup(&backup);
            match result {
                Ok(()) => {
                    log::info!("Deleted");
                    state.borrow_mut().selected_backup = None;
                    refresh_backup_list(&backup_store, &selection_model, &selection_changed_id, &state, &window_c, &restore_btn, &note_btn, &delete_btn);
                    toast_overlay.add_toast(Toast::new("Backup deleted"));
                }
                Err(e) => show_error(&window_c, &format!("Failed to delete backup: {e}")),
            }
        }
    });

    dialog.present();
}
