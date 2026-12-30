//! Billet — per-app gamepad profile editor for Niello Handheld.
//!
//! A standalone GTK4 front-end over the Tongs profile store. All
//! reads/writes go through `tongs` verbs (see store.rs); Billet
//! itself owns no store state. It deliberately has NO association
//! for org.blueak.billet: it resolves to Generic Desktop, so the
//! tool that fixes profile problems works under Generic alone
//! (proposal §6.4). Everything is reachable by keyboard focus
//! navigation (arrows / Tab / Enter / Esc) — focusable list rows,
//! real buttons, standard dialogs, no pointer-only interactions.

mod apps;
mod store;

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Box as GtkBox, Button, Entry, Label, ListBox,
           ListBoxRow, Orientation, Paned, ScrolledWindow, SearchEntry, SelectionMode,
           Stack, StackSwitcher, Window};

use apps::{installed_apps, running_apps, CliArgs, KnownApp};
use store::{Action, Association, BindRow, Profile};

const APP_ID: &str = "org.blueak.billet";

#[derive(Default)]
struct State {
    profiles: Vec<Profile>,
    selected: Option<String>,
    associations: Vec<Association>,
    actions: Vec<Action>,
    armed_app: Option<String>,
}

type Shared = Rc<RefCell<State>>;

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let args = apps::parse_cli_args(&argv[1.min(argv.len())..]);
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(move |app| build_ui(app, &args));
    // Pass only our own name so GTK does not choke on --app/--profile.
    app.run_with_args(&["billet"]);
}

fn selected_profile(st: &Shared) -> Option<Profile> {
    let st = st.borrow();
    let name = st.selected.as_ref()?;
    st.profiles.iter().find(|p| &p.name == name).cloned()
}

fn set_status(label: &Label, msg: &str) {
    label.set_text(msg);
}

fn run_ok(args: Vec<String>) -> Result<String, String> {
    store::run(&args)
}

// ── UI construction ─────────────────────────────────────────────

struct Ui {
    window: ApplicationWindow,
    profile_list: ListBox,
    bind_list: ListBox,
    assoc_list: ListBox,
    unassoc_list: ListBox,
    profile_info: Label,
    armed_label: Label,
    status: Label,
    stack: Stack,
}

fn build_ui(app: &Application, args: &CliArgs) {
    let st: Shared = Rc::new(RefCell::new(State::default()));
    if let Some(a) = &args.app {
        st.borrow_mut().armed_app = Some(a.clone());
    }
    if let Some(p) = &args.profile {
        st.borrow_mut().selected = Some(p.clone());
    }

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Billet")
        .default_width(1100)
        .default_height(700)
        .build();

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    let switcher = StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    let header = gtk4::HeaderBar::new();
    header.set_title_widget(Some(&switcher));
    window.set_titlebar(Some(&header));

    // Left column: profiles.
    let profile_list = ListBox::new();
    profile_list.set_selection_mode(SelectionMode::Single);
    let profile_scroll = ScrolledWindow::new();
    profile_scroll.set_vexpand(true);
    profile_scroll.set_child(Some(&profile_list));
    let btn_new = Button::with_label("Create");
    let btn_copy = Button::with_label("Copy");
    let btn_rename = Button::with_label("Rename");
    let btn_delete = Button::with_label("Delete");
    let btn_refresh = Button::with_label("Refresh");
    let btn_row = GtkBox::new(Orientation::Horizontal, 6);
    for b in [&btn_new, &btn_copy, &btn_rename, &btn_delete, &btn_refresh] {
        btn_row.append(b);
    }
    btn_row.set_margin_top(6);
    btn_row.set_margin_bottom(6);
    let left = GtkBox::new(Orientation::Vertical, 0);
    left.set_size_request(300, -1);
    left.append(&profile_scroll);
    left.append(&btn_row);

    // Bindings page.
    let profile_info = Label::new(None);
    profile_info.set_xalign(0.0);
    profile_info.set_margin_top(8);
    profile_info.set_margin_bottom(8);
    profile_info.set_margin_start(8);
    let bind_list = ListBox::new();
    bind_list.set_selection_mode(SelectionMode::Single);
    let bind_scroll = ScrolledWindow::new();
    bind_scroll.set_vexpand(true);
    bind_scroll.set_child(Some(&bind_list));
    let bind_hint = Label::new(Some(
        "Activate a row (Enter / double-click) to edit its binding. \
         Editing a shipped profile creates your copy automatically.",
    ));
    bind_hint.set_xalign(0.0);
    bind_hint.set_wrap(true);
    bind_hint.set_margin_start(8);
    bind_hint.set_margin_bottom(8);
    let bind_page = GtkBox::new(Orientation::Vertical, 0);
    bind_page.append(&profile_info);
    bind_page.append(&bind_scroll);
    bind_page.append(&bind_hint);
    stack.add_titled(&bind_page, Some("bindings"), "Bindings");

    // Associations page.
    let armed_label = Label::new(None);
    armed_label.set_xalign(0.0);
    armed_label.set_margin_top(8);
    armed_label.set_margin_start(8);
    armed_label.set_wrap(true);
    let assoc_list = ListBox::new();
    assoc_list.set_selection_mode(SelectionMode::Single);
    let assoc_scroll = ScrolledWindow::new();
    assoc_scroll.set_vexpand(true);
    assoc_scroll.set_child(Some(&assoc_list));
    let btn_assign = Button::with_label("Assign profile…");
    let btn_unassign = Button::with_label("Unassign");
    let btn_create_for = Button::with_label("Create profile for app…");
    let assoc_btn_row = GtkBox::new(Orientation::Horizontal, 6);
    for b in [&btn_assign, &btn_unassign, &btn_create_for] {
        assoc_btn_row.append(b);
    }
    assoc_btn_row.set_margin_top(6);
    assoc_btn_row.set_margin_bottom(6);
    let unassoc_title = Label::new(Some("Unassociated known apps (current resolution)"));
    unassoc_title.set_xalign(0.0);
    unassoc_title.set_margin_start(8);
    let unassoc_list = ListBox::new();
    unassoc_list.set_selection_mode(SelectionMode::None);
    let unassoc_scroll = ScrolledWindow::new();
    unassoc_scroll.set_min_content_height(140);
    unassoc_scroll.set_child(Some(&unassoc_list));
    let assoc_page = GtkBox::new(Orientation::Vertical, 0);
    assoc_page.append(&armed_label);
    assoc_page.append(&assoc_scroll);
    assoc_page.append(&assoc_btn_row);
    assoc_page.append(&unassoc_title);
    assoc_page.append(&unassoc_scroll);
    stack.add_titled(&assoc_page, Some("associations"), "Associations");

    let status = Label::new(None);
    status.set_xalign(0.0);
    status.set_margin_start(8);
    status.set_margin_top(4);
    status.set_margin_bottom(4);
    status.set_wrap(true);

    let right = GtkBox::new(Orientation::Vertical, 0);
    right.append(&stack);
    right.append(&status);

    let paned = Paned::new(Orientation::Horizontal);
    paned.set_start_child(Some(&left));
    paned.set_end_child(Some(&right));
    paned.set_position(320);
    window.set_child(Some(&paned));

    let ui = Rc::new(Ui {
        window: window.clone(),
        profile_list,
        bind_list,
        assoc_list,
        unassoc_list,
        profile_info,
        armed_label,
        status,
        stack: stack.clone(),
    });

    wire(&ui, &st, &btn_new, &btn_copy, &btn_rename, &btn_delete, &btn_refresh,
         &btn_assign, &btn_unassign, &btn_create_for);

    refresh_all(&ui, &st);
    if args.app.is_some() {
        ui.stack.set_visible_child_name("associations");
    }
    window.present();
}

// ── Refresh ─────────────────────────────────────────────────────

fn refresh_all(ui: &Rc<Ui>, st: &Shared) {
    refresh_profiles(ui, st);
    refresh_binds(ui, st);
    refresh_associations(ui, st);
}

fn clear_list(list: &ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn header_row(text: &str) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    let l = Label::new(None);
    l.set_markup(&format!("<b>{}</b>", glib::markup_escape_text(text)));
    l.set_xalign(0.0);
    l.set_margin_top(6);
    l.set_margin_bottom(2);
    row.set_child(Some(&l));
    row
}

fn refresh_profiles(ui: &Rc<Ui>, st: &Shared) {
    match run_ok(store::args_profiles_list()) {
        Ok(out) => {
            let profiles = store::user_profiles(&out);
            let mut s = st.borrow_mut();
            if s.selected.is_none() {
                s.selected = profiles.first().map(|p| p.name.clone());
            }
            if let Some(sel) = &s.selected {
                if !profiles.iter().any(|p| &p.name == sel) {
                    s.selected = profiles.first().map(|p| p.name.clone());
                }
            }
            s.profiles = profiles;
        }
        Err(e) => {
            set_status(&ui.status, &format!("tongs profiles list failed: {e}"));
            st.borrow_mut().profiles = Vec::new();
        }
    }
    // Clone out of the RefCell first: populating the list fires
    // row-selected signals whose handler borrow_mut()s the state.
    let (profiles, selected) = {
        let s = st.borrow();
        (s.profiles.clone(), s.selected.clone())
    };
    clear_list(&ui.profile_list);
    let mut row_to_select: Option<ListBoxRow> = None;
    for (title, yours) in [("Yours", true), ("Shipped", false)] {
        let group: Vec<&Profile> = profiles.iter().filter(|p| p.is_yours() == yours).collect();
        if group.is_empty() {
            continue;
        }
        ui.profile_list.append(&header_row(title));
        for p in group {
            let row = ListBoxRow::new();
            row.set_widget_name(&p.name);
            let b = GtkBox::new(Orientation::Horizontal, 8);
            let name = Label::new(Some(&p.label));
            name.set_xalign(0.0);
            name.set_hexpand(true);
            let badge = Label::new(Some(p.class_badge()));
            let mut extra = String::new();
            if p.is_modified() {
                extra.push_str("modified");
            }
            let store_name = Label::new(Some(&p.name));
            store_name.add_css_class("dim-label");
            let extra_l = Label::new(Some(&extra));
            extra_l.add_css_class("dim-label");
            b.append(&name);
            b.append(&store_name);
            b.append(&badge);
            b.append(&extra_l);
            row.set_child(Some(&b));
            ui.profile_list.append(&row);
            if selected.as_deref() == Some(p.name.as_str()) {
                row_to_select = Some(row);
            }
        }
    }
    // Select last, with no borrow held: the row-selected handler
    // borrow_mut()s the state and refreshes the bindings pane.
    if let Some(row) = row_to_select {
        ui.profile_list.select_row(Some(&row));
    }
}

fn refresh_binds(ui: &Rc<Ui>, st: &Shared) {
    clear_list(&ui.bind_list);
    let Some(p) = selected_profile(st) else {
        ui.profile_info.set_text("No profile selected.");
        return;
    };
    ui.profile_info.set_markup(&format!(
        "<b>{}</b>  ({}) · {} · {}",
        glib::markup_escape_text(&p.label),
        glib::markup_escape_text(&p.name),
        p.class_badge(),
        glib::markup_escape_text(&p.origin),
    ));
    match run_ok(store::args_binds_list(Some(&p.name))) {
        Ok(out) => {
            for row in store::parse_binds(&out) {
                ui.bind_list.append(&bind_row_widget(&row));
            }
        }
        Err(e) => set_status(&ui.status, &format!("tongs binds list failed: {e}")),
    }
}

fn bind_row_widget(r: &BindRow) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_widget_name(&r.control);
    let b = GtkBox::new(Orientation::Horizontal, 8);
    let disp = Label::new(Some(&r.display));
    disp.set_xalign(0.0);
    disp.set_size_request(150, -1);
    let group = Label::new(Some(&r.group));
    group.add_css_class("dim-label");
    group.set_size_request(80, -1);
    let label_text = if r.label.is_empty() && (r.spec.is_empty() || r.spec == "none") {
        "(unbound)".to_string()
    } else {
        r.label.clone()
    };
    let binding = Label::new(Some(&label_text));
    binding.set_xalign(0.0);
    binding.set_hexpand(true);
    b.append(&disp);
    b.append(&group);
    b.append(&binding);
    if r.reserved {
        let res = Label::new(Some("shell-critical"));
        res.add_css_class("dim-label");
        b.append(&res);
    }
    row.set_child(Some(&b));
    row
}

fn refresh_associations(ui: &Rc<Ui>, st: &Shared) {
    match run_ok(store::args_associations()) {
        Ok(out) => st.borrow_mut().associations = store::parse_associations(&out),
        Err(e) => {
            set_status(&ui.status, &format!("tongs profiles associations failed: {e}"));
            st.borrow_mut().associations = Vec::new();
        }
    }
    // Armed-app banner (deep link from the switcher).
    {
        let s = st.borrow();
        match &s.armed_app {
            Some(app) => {
                let cur = s.associations.iter().find(|a| &a.app_id == app);
                let text = match cur {
                    Some(a) => format!(
                        "App from switcher: {app} — currently associated with {} ({}). \
                         Select a profile on the left and use Assign profile… to change it.",
                        a.profile, a.source
                    ),
                    None => format!(
                        "App from switcher: {app} — no association yet. \
                         Select a profile on the left and use Assign profile…, \
                         or Create profile for app…."
                    ),
                };
                ui.armed_label.set_text(&text);
            }
            None => ui.armed_label.set_text(""),
        }
    }
    clear_list(&ui.assoc_list);
    {
        let s = st.borrow();
        for a in &s.associations {
            ui.assoc_list.append(&assoc_row_widget(a));
        }
    }
    refresh_unassociated(ui, st);
}

fn assoc_row_widget(a: &Association) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_widget_name(&a.app_id);
    let b = GtkBox::new(Orientation::Horizontal, 8);
    let app = Label::new(Some(&a.app_id));
    app.set_xalign(0.0);
    app.set_hexpand(true);
    let prof = Label::new(Some(&a.profile));
    let src = Label::new(Some(if a.source == "yours" { "yours" } else { "shipped" }));
    src.add_css_class("dim-label");
    b.append(&app);
    b.append(&prof);
    b.append(&src);
    row.set_child(Some(&b));
    row
}

fn refresh_unassociated(ui: &Rc<Ui>, st: &Shared) {
    clear_list(&ui.unassoc_list);
    let associated: HashSet<String> = st
        .borrow()
        .associations
        .iter()
        .map(|a| a.app_id.clone())
        .collect();
    let mut known: Vec<KnownApp> = Vec::new();
    for a in running_apps().into_iter().chain(installed_apps()) {
        if !associated.contains(&a.app_id) && !known.iter().any(|k| k.app_id == a.app_id) {
            known.push(a);
        }
    }
    for app in known {
        let row = ListBoxRow::new();
        let b = GtkBox::new(Orientation::Horizontal, 8);
        let name = Label::new(Some(&app.name));
        name.set_xalign(0.0);
        let id = Label::new(Some(&app.app_id));
        id.add_css_class("dim-label");
        id.set_hexpand(true);
        let res_text = match run_ok(store::args_resolve(&app.app_id)) {
            Ok(out) => {
                let r = store::parse_resolve(&out);
                if r.transparent {
                    "transparent (shell surface)".to_string()
                } else {
                    format!(
                        "→ {} ({})",
                        r.label.unwrap_or_else(|| r.profile.clone().unwrap_or_default()),
                        r.why.unwrap_or_else(|| "?".into())
                    )
                }
            }
            Err(_) => "→ (resolve failed)".to_string(),
        };
        let res = Label::new(Some(&res_text));
        b.append(&name);
        b.append(&id);
        b.append(&res);
        row.set_child(Some(&b));
        ui.unassoc_list.append(&row);
    }
}

// ── Wiring ──────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn wire(
    ui: &Rc<Ui>,
    st: &Shared,
    btn_new: &Button,
    btn_copy: &Button,
    btn_rename: &Button,
    btn_delete: &Button,
    btn_refresh: &Button,
    btn_assign: &Button,
    btn_unassign: &Button,
    btn_create_for: &Button,
) {
    // Profile selection.
    {
        let ui = ui.clone();
        let st = st.clone();
        let ui_c = ui.clone();
        let st_c = st.clone();
        ui.profile_list.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                let name = row.widget_name().to_string();
                if !name.is_empty() {
                    st_c.borrow_mut().selected = Some(name);
                    refresh_binds(&ui_c, &st_c);
                }
            }
        });
    }
    {
        let ui = ui.clone();
        let st = st.clone();
        btn_refresh.connect_clicked(move |_| refresh_all(&ui, &st));
    }
    // Create: chooser between blank and copy.
    {
        let ui = ui.clone();
        let st = st.clone();
        btn_new.connect_clicked(move |_| {
            let ui2 = ui.clone();
            let st2 = st.clone();
            prompt_name(&ui.window, "Create profile", "", "Profile name", move |name| {
                match run_ok(store::args_profiles_create(&name)) {
                    Ok(_) => {
                        st2.borrow_mut().selected = Some(name.clone());
                        set_status(&ui2.status, &format!("Created blank profile {name}."));
                        refresh_all(&ui2, &st2);
                    }
                    Err(e) => set_status(&ui2.status, &format!("Create failed: {e}")),
                }
            });
        });
    }
    // Copy selected profile under a new name.
    {
        let ui = ui.clone();
        let st = st.clone();
        btn_copy.connect_clicked(move |_| {
            let Some(src) = selected_profile(&st) else {
                set_status(&ui.status, "Select a profile to copy first.");
                return;
            };
            let ui2 = ui.clone();
            let st2 = st.clone();
            prompt_name(&ui.window, "Copy profile", &format!("{}-copy", src.name),
                        "New profile name", move |dst| {
                match run_ok(store::args_profiles_copy(&src.name, &dst)) {
                    Ok(_) => {
                        st2.borrow_mut().selected = Some(dst.clone());
                        set_status(&ui2.status, &format!("Copied {} → {dst}.", src.name));
                        refresh_all(&ui2, &st2);
                    }
                    Err(e) => set_status(&ui2.status, &format!("Copy failed: {e}")),
                }
            });
        });
    }
    // Rename (the verb rewrites associations).
    {
        let ui = ui.clone();
        let st = st.clone();
        btn_rename.connect_clicked(move |_| {
            let Some(src) = selected_profile(&st) else {
                set_status(&ui.status, "Select a profile to rename first.");
                return;
            };
            let ui2 = ui.clone();
            let st2 = st.clone();
            let old_name = src.name.clone();
            let old_for_closure = old_name.clone();
            prompt_name(&ui.window, "Rename profile", &old_name, "New name", move |new| {
                match run_ok(store::args_profiles_rename(&old_for_closure, &new)) {
                    Ok(_) => {
                        st2.borrow_mut().selected = Some(new.clone());
                        set_status(&ui2.status, &format!("Renamed {old_for_closure} → {new}."));
                        refresh_all(&ui2, &st2);
                    }
                    Err(e) => set_status(&ui2.status, &format!("Rename failed: {e}")),
                }
            });
        });
    }
    // Delete with the §6.3 blast-radius confirm.
    {
        let ui = ui.clone();
        let st = st.clone();
        btn_delete.connect_clicked(move |_| {
            let Some(p) = selected_profile(&st) else {
                set_status(&ui.status, "Select a profile to delete first.");
                return;
            };
            let affected: Vec<String> = st
                .borrow()
                .associations
                .iter()
                .filter(|a| a.profile == p.name)
                .map(|a| a.app_id.clone())
                .collect();
            let ui2 = ui.clone();
            let st2 = st.clone();
            let pname = p.name.clone();
            let do_delete = move |force: bool, ui3: &Rc<Ui>, st3: &Shared| {
                match run_ok(store::args_profiles_delete(&pname, force)) {
                    Ok(msg) => {
                        set_status(&ui3.status, msg.trim());
                        refresh_all(ui3, st3);
                    }
                    Err(e) => set_status(&ui3.status, &format!("Delete failed: {e}")),
                }
            };
            if affected.is_empty() {
                let msg = format!(
                    "Delete your copy of {}? If a shipped profile of the same name \
                     exists it becomes effective again (factory restore).",
                    p.name
                );
                confirm(&ui.window, "Delete profile", &msg, move || do_delete(false, &ui2, &st2));
            } else {
                let msg = format!(
                    "{} is associated with these apps:\n{}\n\nDeleting it clears those \
                     associations; the apps fall back down the ladder (detection, \
                     else Generic Desktop). Continue?",
                    p.name,
                    affected.join(", ")
                );
                confirm(&ui.window, "Delete profile with associations", &msg,
                        move || do_delete(true, &ui2, &st2));
            }
        });
    }
    // Binding edit on row activation.
    {
        let ui = ui.clone();
        let st = st.clone();
        let ui_c = ui.clone();
        let st_c = st.clone();
        ui.bind_list.connect_row_activated(move |_, row| {
            let control = row.widget_name().to_string();
            let Some(p) = selected_profile(&st_c) else { return };
            // Current spec for this control.
            let spec = run_ok(store::args_binds_list(Some(&p.name)))
                .map(|out| {
                    store::parse_binds(&out)
                        .into_iter()
                        .find(|b| b.control == control)
                        .map(|b| b.spec)
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            open_binding_editor(&ui_c, &st_c, &p, &control, &spec);
        });
    }
    // Assign: app picker, then associate armed/picked app with the
    // profile selected in the left column.
    {
        let ui = ui.clone();
        let st = st.clone();
        btn_assign.connect_clicked(move |_| {
            let Some(p) = selected_profile(&st) else {
                set_status(&ui.status, "Select a profile on the left first.");
                return;
            };
            let armed = st.borrow().armed_app.clone();
            let ui2 = ui.clone();
            let st2 = st.clone();
            pick_app(&ui.window, armed.as_deref(), move |app_id| {
                match run_ok(store::args_associate(&app_id, &p.name)) {
                    Ok(_) => {
                        set_status(&ui2.status, &format!("{app_id} → {}.", p.name));
                        refresh_associations(&ui2, &st2);
                    }
                    Err(e) => set_status(&ui2.status, &format!("Associate failed: {e}")),
                }
            });
        });
    }
    // Unassign the selected association row.
    {
        let ui = ui.clone();
        let st = st.clone();
        btn_unassign.connect_clicked(move |_| {
            let Some(row) = ui.assoc_list.selected_row() else {
                set_status(&ui.status, "Select an association first.");
                return;
            };
            let app_id = row.widget_name().to_string();
            match run_ok(store::args_unassociate(&app_id)) {
                Ok(_) => {
                    set_status(&ui.status, &format!("Association removed for {app_id}."));
                    refresh_associations(&ui, &st);
                }
                Err(e) => set_status(&ui.status, &format!("Unassign failed: {e}")),
            }
        });
    }
    // Create-for-app: picker, then the verb (copies the app's
    // currently resolved profile and associates it).
    {
        let ui = ui.clone();
        let st = st.clone();
        btn_create_for.connect_clicked(move |_| {
            let armed = st.borrow().armed_app.clone();
            let ui2 = ui.clone();
            let st2 = st.clone();
            pick_app(&ui.window, armed.as_deref(), move |app_id| {
                match run_ok(store::args_create_for_app(&app_id, None)) {
                    Ok(msg) => {
                        set_status(&ui2.status, msg.trim());
                        refresh_all(&ui2, &st2);
                    }
                    Err(e) => set_status(&ui2.status, &format!("Create-for-app failed: {e}")),
                }
            });
        });
    }
    // Double-click / Enter on an association row reassigns it.
    {
        let ui = ui.clone();
        let st = st.clone();
        let ui_c = ui.clone();
        let st_c = st.clone();
        ui.assoc_list.connect_row_activated(move |_, row| {
            let app_id = row.widget_name().to_string();
            let ui2 = ui_c.clone();
            let st2 = st_c.clone();
            pick_profile(&ui_c.window, st_c.borrow().profiles.clone(), move |profile| {
                match run_ok(store::args_associate(&app_id, &profile)) {
                    Ok(_) => {
                        set_status(&ui2.status, &format!("{app_id} → {profile}."));
                        refresh_associations(&ui2, &st2);
                    }
                    Err(e) => set_status(&ui2.status, &format!("Reassign failed: {e}")),
                }
            });
        });
    }
}

// ── Dialogs ─────────────────────────────────────────────────────

fn dialog_window(parent: &ApplicationWindow, title: &str, w: i32, h: i32) -> Window {
    let win = Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(w)
        .default_height(h)
        .build();
    win
}

fn prompt_name(
    parent: &ApplicationWindow,
    title: &str,
    initial: &str,
    label_text: &str,
    on_ok: impl Fn(String) + 'static,
) {
    let win = dialog_window(parent, title, 360, -1);
    let b = GtkBox::new(Orientation::Vertical, 8);
    b.set_margin_top(12);
    b.set_margin_bottom(12);
    b.set_margin_start(12);
    b.set_margin_end(12);
    let l = Label::new(Some(label_text));
    l.set_xalign(0.0);
    let entry = Entry::new();
    entry.set_text(initial);
    let row = GtkBox::new(Orientation::Horizontal, 6);
    let cancel = Button::with_label("Cancel");
    let ok = Button::with_label("OK");
    row.append(&cancel);
    row.append(&ok);
    b.append(&l);
    b.append(&entry);
    b.append(&row);
    win.set_child(Some(&b));
    let w = win.clone();
    cancel.connect_clicked(move |_| w.close());
    let w2 = win.clone();
    let on_ok = Rc::new(on_ok);
    let on_ok2 = on_ok.clone();
    let entry2 = entry.clone();
    ok.connect_clicked(move |_| {
        let v = entry2.text().to_string();
        if !v.trim().is_empty() {
            on_ok(v.trim().to_string());
        }
        w2.close();
    });
    let w = win.clone();
    entry.connect_activate(move |e| {
        let v = e.text().to_string();
        if !v.trim().is_empty() {
            on_ok2(v.trim().to_string());
        }
        w.close();
    });
    win.present();
    entry.grab_focus();
}

fn confirm(parent: &ApplicationWindow, title: &str, message: &str, on_yes: impl Fn() + 'static) {
    let win = dialog_window(parent, title, 460, -1);
    let b = GtkBox::new(Orientation::Vertical, 8);
    b.set_margin_top(12);
    b.set_margin_bottom(12);
    b.set_margin_start(12);
    b.set_margin_end(12);
    let l = Label::new(Some(message));
    l.set_xalign(0.0);
    l.set_wrap(true);
    let row = GtkBox::new(Orientation::Horizontal, 6);
    let cancel = Button::with_label("Cancel");
    let yes = Button::with_label("Confirm");
    row.append(&cancel);
    row.append(&yes);
    b.append(&l);
    b.append(&row);
    win.set_child(Some(&b));
    let w = win.clone();
    cancel.connect_clicked(move |_| w.close());
    let w2 = win.clone();
    yes.connect_clicked(move |_| {
        on_yes();
        w2.close();
    });
    win.present();
}

/// Profile chooser (for reassigning an association).
fn pick_profile(
    parent: &ApplicationWindow,
    profiles: Vec<Profile>,
    on_pick: impl Fn(String) + 'static,
) {
    let win = dialog_window(parent, "Choose profile", 360, 420);
    let list = ListBox::new();
    for p in &profiles {
        let row = ListBoxRow::new();
        row.set_widget_name(&p.name);
        let l = Label::new(Some(&format!("{}  ({}) · {}", p.label, p.name, p.class_badge())));
        l.set_xalign(0.0);
        row.set_child(Some(&l));
        list.append(&row);
    }
    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));
    win.set_child(Some(&scroll));
    let w = win.clone();
    list.connect_row_activated(move |_, row| {
        on_pick(row.widget_name().to_string());
        w.close();
    });
    win.present();
}

/// App picker with three sources: running apps, installed apps
/// (searchable), and a manual app-id entry.
fn pick_app(parent: &ApplicationWindow, prefill: Option<&str>, on_pick: impl Fn(String) + 'static) {
    let win = dialog_window(parent, "Choose app", 480, 520);
    let b = GtkBox::new(Orientation::Vertical, 6);
    b.set_margin_top(10);
    b.set_margin_bottom(10);
    b.set_margin_start(10);
    b.set_margin_end(10);
    let manual_label = Label::new(Some("App id (manual entry, or pick below):"));
    manual_label.set_xalign(0.0);
    let manual = Entry::new();
    if let Some(p) = prefill {
        manual.set_text(p);
    }
    let use_manual = Button::with_label("Use this app id");
    let search = SearchEntry::new();
    search.set_placeholder_text(Some("Search installed / running apps"));
    let list = ListBox::new();

    let mut apps: Vec<(String, KnownApp)> = Vec::new();
    for a in running_apps() {
        apps.push(("Running".into(), a));
    }
    for a in installed_apps() {
        if !apps.iter().any(|(_, x)| x.app_id == a.app_id) {
            apps.push(("Installed".into(), a));
        }
    }
    let apps = Rc::new(apps);
    let fill = {
        let list = list.clone();
        let apps = apps.clone();
        move |filter: &str| {
            clear_list(&list);
            let f = filter.to_lowercase();
            for (src, a) in apps.iter() {
                if !f.is_empty()
                    && !a.name.to_lowercase().contains(&f)
                    && !a.app_id.to_lowercase().contains(&f)
                {
                    continue;
                }
                let row = ListBoxRow::new();
                row.set_widget_name(&a.app_id);
                let l = Label::new(Some(&format!("{src}: {}  ({})", a.name, a.app_id)));
                l.set_xalign(0.0);
                row.set_child(Some(&l));
                list.append(&row);
            }
        }
    };
    fill("");
    let fill2 = fill.clone();
    search.connect_search_changed(move |s| fill2(&s.text()));
    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));
    b.append(&manual_label);
    b.append(&manual);
    b.append(&use_manual);
    b.append(&search);
    b.append(&scroll);
    win.set_child(Some(&b));

    let on_pick = Rc::new(on_pick);
    let w = win.clone();
    let on2 = on_pick.clone();
    let manual2 = manual.clone();
    use_manual.connect_clicked(move |_| {
        let v = manual2.text().to_string();
        if !v.trim().is_empty() {
            on2(v.trim().to_string());
            w.close();
        }
    });
    let w2 = win.clone();
    list.connect_row_activated(move |_, row| {
        on_pick(row.widget_name().to_string());
        w2.close();
    });
    win.present();
    manual.grab_focus();
}

/// The binding editor: searchable catalogue picker grouped by
/// category, a spec entry (chords are '+'-joined spec strings),
/// catalogue insertion (replace or append-as-chord), press-to-
/// capture, Clear ("none"), and Apply via `tongs binds set`.
fn open_binding_editor(
    ui: &Rc<Ui>,
    st: &Shared,
    profile: &Profile,
    control: &str,
    current_spec: &str,
) {
    // Load (and cache) the action catalogue.
    if st.borrow().actions.is_empty() {
        if let Ok(out) = run_ok(store::args_binds_actions()) {
            st.borrow_mut().actions = store::parse_actions(&out);
        }
    }
    let actions = st.borrow().actions.clone();

    let title = format!("Bind {control} — {}", profile.label);
    let win = dialog_window(&ui.window, &title, 560, 560);
    let b = GtkBox::new(Orientation::Vertical, 6);
    b.set_margin_top(10);
    b.set_margin_bottom(10);
    b.set_margin_start(10);
    b.set_margin_end(10);

    let spec_label = Label::new(Some(
        "Binding spec (chords join specs with '+', e.g. keyboard:KeyLeftCtrl+keyboard:KeyLeft):",
    ));
    spec_label.set_xalign(0.0);
    spec_label.set_wrap(true);
    let spec_entry = Entry::new();
    spec_entry.set_text(if current_spec.is_empty() { "none" } else { current_spec });
    let search = SearchEntry::new();
    search.set_placeholder_text(Some("Search the action catalogue"));
    let list = ListBox::new();

    let actions = Rc::new(actions);
    let fill = {
        let list = list.clone();
        let actions = actions.clone();
        move |filter: &str| {
            clear_list(&list);
            let f = filter.to_lowercase();
            let mut last_cat = String::new();
            for a in actions.iter() {
                if !f.is_empty()
                    && !a.label.to_lowercase().contains(&f)
                    && !a.spec.to_lowercase().contains(&f)
                    && !a.category.to_lowercase().contains(&f)
                {
                    continue;
                }
                if a.category != last_cat {
                    list.append(&header_row(&a.category));
                    last_cat = a.category.clone();
                }
                let row = ListBoxRow::new();
                row.set_widget_name(&a.spec);
                let l = Label::new(Some(&format!("{}  ({})", a.label, a.spec)));
                l.set_xalign(0.0);
                row.set_child(Some(&l));
                list.append(&row);
            }
        }
    };
    fill("");
    let fill2 = fill.clone();
    search.connect_search_changed(move |s| fill2(&s.text()));

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));

    let btn_use = Button::with_label("Use selected action");
    let btn_chord = Button::with_label("Append as chord (+)");
    let btn_capture = Button::with_label("Capture control press");
    let capture_status = Label::new(None);
    capture_status.set_xalign(0.0);
    let btn_clear = Button::with_label("Clear (none)");
    let btn_apply = Button::with_label("Apply");
    let btn_cancel = Button::with_label("Cancel");
    let row1 = GtkBox::new(Orientation::Horizontal, 6);
    row1.append(&btn_use);
    row1.append(&btn_chord);
    row1.append(&btn_capture);
    let row2 = GtkBox::new(Orientation::Horizontal, 6);
    row2.append(&btn_clear);
    row2.append(&btn_apply);
    row2.append(&btn_cancel);

    b.append(&spec_label);
    b.append(&spec_entry);
    b.append(&search);
    b.append(&scroll);
    b.append(&row1);
    b.append(&capture_status);
    b.append(&row2);
    win.set_child(Some(&b));

    let picked_spec = |list: &ListBox| -> Option<String> {
        let row = list.selected_row()?;
        let name = row.widget_name().to_string();
        if name.is_empty() { None } else { Some(name) }
    };
    {
        let spec_entry = spec_entry.clone();
        let list = list.clone();
        btn_use.connect_clicked(move |_| {
            if let Some(s) = picked_spec(&list) {
                spec_entry.set_text(&s);
            }
        });
    }
    {
        let spec_entry = spec_entry.clone();
        let list = list.clone();
        btn_chord.connect_clicked(move |_| {
            if let Some(s) = picked_spec(&list) {
                let cur = spec_entry.text().to_string();
                if cur.is_empty() || cur == "none" {
                    spec_entry.set_text(&s);
                } else {
                    spec_entry.set_text(&format!("{cur}+{s}"));
                }
            }
        });
    }
    {
        let list = list.clone();
        let spec_entry = spec_entry.clone();
        list.connect_row_activated(move |_, row| {
            let name = row.widget_name().to_string();
            if !name.is_empty() {
                spec_entry.set_text(&name);
            }
        });
    }
    {
        let spec_entry = spec_entry.clone();
        btn_clear.connect_clicked(move |_| spec_entry.set_text("none"));
    }
    // Press-to-capture runs on a thread (it blocks up to the
    // daemon's capture timeout); poll the result on the main loop.
    {
        let capture_status = capture_status.clone();
        btn_capture.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            capture_status.set_text("Capture armed — press a pad control…");
            let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
            std::thread::spawn(move || {
                let _ = tx.send(store::run(&store::args_binds_capture()));
            });
            let btn = btn.clone();
            let capture_status = capture_status.clone();
            glib::timeout_add_local(Duration::from_millis(200), move || {
                match rx.try_recv() {
                    Ok(Ok(id)) => {
                        capture_status
                            .set_text(&format!("Captured control: {} (informational)", id.trim()));
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        capture_status.set_text(&format!("Capture failed: {e}"));
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                }
            });
        });
    }
    {
        let w = win.clone();
        btn_cancel.connect_clicked(move |_| w.close());
    }
    {
        let ui = ui.clone();
        let st = st.clone();
        let profile_name = profile.name.clone();
        let control = control.to_string();
        let w = win.clone();
        let spec_entry2 = spec_entry.clone();
        btn_apply.connect_clicked(move |_| {
            let spec = spec_entry2.text().to_string();
            let spec = if spec.trim().is_empty() { "none".to_string() } else { spec.trim().to_string() };
            match run_ok(store::args_binds_set(&control, &spec, Some(&profile_name))) {
                Ok(msg) => {
                    set_status(&ui.status, msg.trim());
                    // A write to a shipped profile creates the user
                    // shadow copy: the profile groups may change.
                    refresh_profiles(&ui, &st);
                    refresh_binds(&ui, &st);
                }
                Err(e) => set_status(&ui.status, &format!("Bind failed: {e}")),
            }
            w.close();
        });
    }
    win.present();
    spec_entry.grab_focus();
}
