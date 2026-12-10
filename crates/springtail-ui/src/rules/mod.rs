//! The Rules window (spec 005).

pub mod matching;
pub mod refresh;
pub mod view_model;
pub mod window;

use gpui::{App, AppContext, Entity, Global};
use springtail_rules::library::{Library, LibraryFile};
use view_model::RulesViewModel;

/// The one rule library the app edits, shared by every window that shows rules.
pub struct RulesModel(Entity<RulesViewModel>);

impl Global for RulesModel {}

impl RulesModel {
    pub fn get(cx: &App) -> Entity<RulesViewModel> {
        cx.global::<RulesModel>().0.clone()
    }

    pub fn try_get(cx: &App) -> Option<Entity<RulesViewModel>> {
        cx.try_global::<RulesModel>().map(|m| m.0.clone())
    }
}

/// Makes `lib` the app's rule library, saved to `file` on every edit (none in tests).
pub fn install(lib: Library, file: Option<LibraryFile>, cx: &mut App) {
    let model = cx.new(|_| RulesViewModel::new(lib, file));
    cx.set_global(RulesModel(model));
}

/// Milliseconds since the Unix epoch, for "recently changed".
pub fn now() -> springtail_rules::model::Timestamp {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    springtail_rules::model::Timestamp(ms)
}

/// Where the app keeps its rule library.
pub fn default_library_file() -> LibraryFile {
    LibraryFile(crate::capture::support_dir().join("rules.json"))
}

fn window_options(cx: &App) -> gpui::WindowOptions {
    use gpui::{Bounds, TitlebarOptions, WindowBounds, point, px, size};
    gpui::WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1080.), px(640.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Rules".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(18.), px(18.))),
        }),
        window_min_size: Some(size(px(820.), px(420.))),
        ..Default::default()
    }
}

/// Brings the Rules window to the front, opening it if needed (View ▸ Show Rules, ⌘2).
pub fn show_rules(
    cx: &mut App,
) -> gpui::Task<anyhow::Result<gpui::WindowHandle<window::RulesWindow>>> {
    cx.activate(true);
    if let Some(handle) = cx
        .windows()
        .into_iter()
        .find_map(|w| w.downcast::<window::RulesWindow>())
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return gpui::Task::ready(Ok(handle));
    }
    let options = window_options(cx);
    cx.open_window(options, |window, cx| {
        window.set_window_title("Rules");
        cx.new(|cx| window::RulesWindow::new(window, cx))
    })
}

/// A sample library for `--demo` and screenshots.
pub fn demo_library() -> Library {
    use springtail_rules::model::*;
    let rule = |action, process: Process, remote: Remote, ports, note: Option<&str>| Rule {
        id: RuleId(0),
        action,
        process,
        direction: Direction::Out,
        remote,
        ports,
        protocol: Protocol::Any,
        enabled: true,
        lifetime: Lifetime::Forever,
        note: note.map(str::to_owned),
    };
    let signed = |id: &str| Process::Signed {
        signing_id: id.into(),
        team_id: None,
    };
    let mut lib = Library::default();
    let mine = lib.groups()[0].id;
    let work = lib.add_group("Work");
    let entries = [
        (
            mine,
            rule(
                Action::Allow,
                signed("com.example.safari"),
                Remote::Any,
                Ports::Single(443),
                Some("Web browsing"),
            ),
        ),
        (
            mine,
            rule(
                Action::Deny,
                Process::Any,
                Remote::Domain("doubleclick.net".into()),
                Ports::Any,
                None,
            ),
        ),
        (
            mine,
            rule(
                Action::Deny,
                Process::Any,
                Remote::Host("ads.doubleclick.net".into()),
                Ports::Any,
                None,
            ),
        ),
        (
            mine,
            rule(
                Action::Allow,
                signed("com.example.spotify"),
                Remote::Domain("spotify.com".into()),
                Ports::Any,
                None,
            ),
        ),
        (
            mine,
            rule(
                Action::Allow,
                Process::Path("/usr/bin/ssh".into()),
                Remote::Any,
                Ports::Single(22),
                None,
            ),
        ),
        (
            work,
            rule(
                Action::Allow,
                signed("com.example.slack"),
                Remote::Domain("slack.com".into()),
                Ports::Single(443),
                None,
            ),
        ),
        (
            work,
            rule(
                Action::Allow,
                signed("com.example.zoom"),
                Remote::Any,
                Ports::Range(8801, 8810),
                Some("Zoom media"),
            ),
        ),
    ];
    for (g, r) in entries {
        let _ = lib.add_rule(g, r);
    }
    let off = lib.add_rule(
        mine,
        rule(
            Action::Deny,
            signed("com.example.Updater"),
            Remote::Any,
            Ports::Any,
            Some("Paused for now"),
        ),
    );
    if let Ok(id) = off {
        let mut r = lib.rule(id).cloned().expect("just added");
        r.enabled = false;
        let _ = lib.replace_rule(r);
    }
    lib.add_subscription("Tracker Blocklist", "https://example.com/trackers.lsrules");
    lib
}

/// Selects a rule (showing all rules, unfiltered) and brings the Rules window forward
/// (R-RUI-05, and "Show in Rules" later).
pub fn reveal_rule(id: springtail_rules::model::RuleId, cx: &mut App) {
    let Some(model) = RulesModel::try_get(cx) else {
        return;
    };
    model.update(cx, |vm, cx| {
        vm.set_scope(view_model::Scope::All);
        vm.set_filter(None);
        vm.set_query("");
        vm.select(Some(id));
        cx.notify();
    });
    gpui::TaskExt::detach_and_log_err(show_rules(cx), cx);
}
