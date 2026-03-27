use std::cell::RefCell;
use std::rc::Rc;

use gio::ListStore;
use glib::signal::SignalHandlerId;
use glib::BoxedAnyObject;
use gtk4::prelude::*;
use gtk4::{
    ColumnView, ColumnViewColumn, CustomSorter, Label, Orientation, ScrolledWindow,
    SignalListItemFactory, SingleSelection, SortListModel,
};
use libadwaita::{HeaderBar, NavigationPage, ToolbarView};

use crate::models::Backup;
use crate::state::AppState;

pub struct DetailPanel {
    pub page: NavigationPage,
    pub backup_store: ListStore,
    pub selection_model: SingleSelection,
    pub backup_btn: gtk4::Button,
    pub restore_btn: gtk4::Button,
    pub note_btn: gtk4::Button,
    pub delete_btn: gtk4::Button,
    pub selection_changed_id: Rc<SignalHandlerId>,
}

pub fn build_detail(state: Rc<RefCell<AppState>>) -> DetailPanel {
    let backup_store = ListStore::new::<BoxedAnyObject>();
    let sort_model = SortListModel::new(Some(backup_store.clone()), None::<gtk4::Sorter>);
    let selection_model = SingleSelection::new(Some(sort_model.clone()));
    selection_model.set_autoselect(false);
    selection_model.set_can_unselect(true);

    let backup_list = ColumnView::new(Some(selection_model.clone()));
    backup_list.add_css_class("boxed-list");

    backup_list.append_column(&make_text_column(
        "Date",
        true,
        |b: &Backup| b.display_time(),
        |b1, b2| b1.created_at.cmp(&b2.created_at),
    ));
    backup_list.append_column(&make_text_column(
        "File Name",
        true,
        |b: &Backup| b.original_name(),
        |b1, b2| b1.original_name().cmp(&b2.original_name()),
    ));
    backup_list.append_column(&make_text_column(
        "Note",
        true,
        |b: &Backup| b.note.clone().unwrap_or_default(),
        |b1, b2| {
            b1.note
                .as_deref()
                .unwrap_or("")
                .cmp(b2.note.as_deref().unwrap_or(""))
        },
    ));

    sort_model.set_sorter(backup_list.sorter().as_ref());

    let backup_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .margin_start(12)
        .margin_end(12)
        .margin_top(12)
        .margin_bottom(12)
        .child(&backup_list)
        .build();

    let backup_btn = gtk4::Button::builder()
        .label("Backup")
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

    let selection_changed_id: Rc<SignalHandlerId> =
        Rc::new(selection_model.connect_selection_changed({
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

    let page = NavigationPage::builder()
        .title("Backups")
        .child(&detail_toolbar)
        .build();

    DetailPanel {
        page,
        backup_store,
        selection_model,
        backup_btn,
        restore_btn,
        note_btn,
        delete_btn,
        selection_changed_id,
    }
}

pub fn make_text_column<F, C>(title: &str, expand: bool, text_fn: F, cmp_fn: C) -> ColumnViewColumn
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
        item.child()
            .and_downcast::<Label>()
            .unwrap()
            .set_text(&text_fn(&backup));
    });

    let sorter = CustomSorter::new(move |a, b| {
        let a = a
            .downcast_ref::<BoxedAnyObject>()
            .unwrap()
            .borrow::<Backup>();
        let b = b
            .downcast_ref::<BoxedAnyObject>()
            .unwrap()
            .borrow::<Backup>();
        cmp_fn(&a, &b).into()
    });

    let col = ColumnViewColumn::new(Some(title), Some(factory));
    col.set_expand(expand);
    col.set_sorter(Some(&sorter));
    col
}
