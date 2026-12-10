//! Standard macOS menu bar and shortcuts (R-UI-07).

use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, actions};

actions!(
    springtail,
    [
        About,
        OpenSettings,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        NewRule,
        DuplicateRule,
        ImportPcap,
        ExportPcap,
        CloseWindow,
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
        Delete,
        SelectAll,
        Find,
        ToggleSidebar,
        ToggleInspector,
        ToggleHistory,
        ToggleMap,
        ShowMonitor,
        ShowRules,
        Minimize,
        Zoom,
        ShowHelp,
        RevealInFinder,
        SortByName,
        SortByDataIn,
        SortByDataOut,
        FocusNextPane,
        FocusPreviousPane,
    ]
);

/// Every shortcut the app defines, as (keystroke, action). Menus show the same keys.
pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-n", NewRule, None),
        KeyBinding::new("cmd-d", DuplicateRule, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-z", Undo, None),
        KeyBinding::new("shift-cmd-z", Redo, None),
        KeyBinding::new("cmd-x", Cut, None),
        KeyBinding::new("cmd-c", Copy, None),
        KeyBinding::new("cmd-v", Paste, None),
        KeyBinding::new("backspace", Delete, Some("Table")),
        KeyBinding::new("cmd-a", SelectAll, None),
        KeyBinding::new("cmd-f", Find, None),
        KeyBinding::new("alt-cmd-s", ToggleSidebar, None),
        KeyBinding::new("alt-cmd-i", ToggleInspector, None),
        KeyBinding::new("cmd-y", ToggleHistory, None),
        KeyBinding::new("shift-cmd-m", ToggleMap, None),
        KeyBinding::new("cmd-1", ShowMonitor, None),
        KeyBinding::new("cmd-2", ShowRules, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-?", ShowHelp, None),
        KeyBinding::new("cmd-r", RevealInFinder, None),
        // R-UI-09: Tab moves between the monitor's panes.
        KeyBinding::new("tab", FocusNextPane, Some("Monitor")),
        KeyBinding::new("shift-tab", FocusPreviousPane, Some("Monitor")),
    ]
}

/// The full standard menu bar: Springtail, File, Edit, View, Window, Help.
pub fn app_menus() -> Vec<Menu> {
    vec![
        Menu::new("Springtail").items([
            MenuItem::action("About Springtail", About),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Springtail", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Springtail", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Rule…", NewRule),
            MenuItem::separator(),
            MenuItem::action("Import Capture…", ImportPcap),
            MenuItem::action("Export Capture…", ExportPcap),
            MenuItem::separator(),
            MenuItem::action("Reveal in Finder", RevealInFinder),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::action("Delete", Delete),
            MenuItem::action("Duplicate", DuplicateRule),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Find…", Find),
        ]),
        Menu::new("View").items([
            MenuItem::action("Show Network Monitor", ShowMonitor),
            MenuItem::action("Show Rules", ShowRules),
            MenuItem::separator(),
            MenuItem::action("Toggle Sidebar", ToggleSidebar),
            MenuItem::action("Toggle Inspector", ToggleInspector),
            MenuItem::action("Traffic History", ToggleHistory),
            MenuItem::action("World Map", ToggleMap),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new("Sort By").items([
                MenuItem::action("Name", SortByName),
                MenuItem::action("Data In", SortByDataIn),
                MenuItem::action("Data Out", SortByDataOut),
            ])),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
        Menu::new("Help").items([MenuItem::action("Springtail Help", ShowHelp)]),
    ]
}

/// Installs menus, key bindings and the app-level actions.
pub fn install(cx: &mut App) {
    cx.bind_keys(key_bindings());
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.set_menus(app_menus());
}
