use gtk4::prelude::*;
use gtk4::{ListBox, Orientation, ScrolledWindow, SelectionMode};
use libadwaita::prelude::*;
use libadwaita::{ActionRow, HeaderBar, NavigationPage, ToolbarView};

pub fn build_sidebar(save_names: &[(&str, &str)]) -> (ListBox, NavigationPage) {
    let save_list = ListBox::new();
    save_list.set_selection_mode(SelectionMode::Single);
    save_list.add_css_class("navigation-sidebar");
    save_list.add_css_class("transparent-bg");

    for (name, subtitle) in save_names {
        save_list.append(&make_save_row(name, subtitle));
    }

    let save_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .child(&save_list)
        .build();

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

    let sidebar_toolbar = ToolbarView::builder().content(&sidebar_box).build();
    sidebar_toolbar.add_css_class("sidebar-toolbar");
    sidebar_toolbar.add_top_bar(&HeaderBar::new());

    let sidebar_page = NavigationPage::builder()
        .title("Saved Games")
        .child(&sidebar_toolbar)
        .build();
    sidebar_page.add_css_class("sidebar-page");

    (save_list, sidebar_page)
}

pub fn make_save_row(name: &str, subtitle: &str) -> ActionRow {
    let row = ActionRow::new();
    row.set_title(name);
    row.set_tooltip_text(Some(subtitle));
    row
}

pub fn sidebar_buttons(sidebar_page: &NavigationPage) -> SidebarButtons {
    // Walk the widget tree to retrieve the buttons we built in build_sidebar.
    // sidebar_page > ToolbarView > Box (sidebar_box) > Box (btn_box) > buttons
    let toolbar_view = sidebar_page.child().and_downcast::<ToolbarView>().unwrap();
    let sidebar_box = toolbar_view.content().and_downcast::<gtk4::Box>().unwrap();

    let mut children = vec![];
    let mut child = sidebar_box.first_child();
    while let Some(w) = child {
        child = w.next_sibling();
        children.push(w);
    }
    // children[1] is btn_box
    let btn_box = children[1].downcast_ref::<gtk4::Box>().unwrap().clone();
    let mut btns = vec![];
    let mut c = btn_box.first_child();
    while let Some(w) = c {
        c = w.next_sibling();
        btns.push(w.downcast::<gtk4::Button>().unwrap());
    }

    SidebarButtons {
        add_file: btns[0].clone(),
        add_folder: btns[1].clone(),
        edit: btns[2].clone(),
        remove: btns[3].clone(),
    }
}

pub struct SidebarButtons {
    pub add_file: gtk4::Button,
    pub add_folder: gtk4::Button,
    pub edit: gtk4::Button,
    pub remove: gtk4::Button,
}
