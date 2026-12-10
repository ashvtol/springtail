//! R-CC-02: choosing, reordering and resizing Control Center widgets.
use springtail_ui::control_center::layout::{
    LayoutFile, Widget, WidgetKind, WidgetLayout, WidgetSize,
};

fn kinds(l: &WidgetLayout) -> Vec<WidgetKind> {
    l.widgets().iter().map(|w| w.kind).collect()
}

/// R-CC-02: the default layout shows every widget once.
#[test]
fn r_cc_02_default_layout_has_every_widget() {
    let l = WidgetLayout::default();
    let mut got = kinds(&l);
    got.sort();
    let mut all = WidgetKind::ALL.to_vec();
    all.sort();
    assert_eq!(got, all);
    assert!(l.hidden().is_empty());
}

/// R-CC-02: removing a widget hides it; adding it back puts it at the end.
#[test]
fn r_cc_02_choose_widgets() {
    let mut l = WidgetLayout::default();
    l.remove(WidgetKind::Graph);
    assert!(!kinds(&l).contains(&WidgetKind::Graph));
    assert_eq!(l.hidden(), [WidgetKind::Graph]);
    l.add(WidgetKind::Graph);
    assert_eq!(kinds(&l).last(), Some(&WidgetKind::Graph));
    l.add(WidgetKind::Graph);
    assert_eq!(
        kinds(&l)
            .iter()
            .filter(|k| **k == WidgetKind::Graph)
            .count(),
        1,
        "added once"
    );
}

/// R-CC-02: widgets move up and down one place at a time, stopping at the ends.
#[test]
fn r_cc_02_reorder_widgets() {
    let mut l = WidgetLayout::new(vec![
        Widget::full(WidgetKind::Rates),
        Widget::full(WidgetKind::Graph),
        Widget::full(WidgetKind::TopApps),
    ]);
    l.move_by(WidgetKind::TopApps, -1);
    assert_eq!(
        kinds(&l),
        [WidgetKind::Rates, WidgetKind::TopApps, WidgetKind::Graph]
    );
    l.move_by(WidgetKind::TopApps, -5);
    assert_eq!(
        kinds(&l),
        [WidgetKind::TopApps, WidgetKind::Rates, WidgetKind::Graph]
    );
    l.move_by(WidgetKind::TopApps, 1);
    assert_eq!(
        kinds(&l),
        [WidgetKind::Rates, WidgetKind::TopApps, WidgetKind::Graph]
    );
    l.move_by(WidgetKind::DnsLookups, 1); // not shown: no change
    assert_eq!(l.widgets().len(), 3);
}

/// R-CC-02: half-width widgets sit side by side; a full one gets its own row.
#[test]
fn r_cc_02_resize_packs_rows() {
    let mut l = WidgetLayout::new(vec![
        Widget::full(WidgetKind::Rates),
        Widget::full(WidgetKind::DnsLookups),
        Widget::full(WidgetKind::Graph),
        Widget::full(WidgetKind::TopApps),
    ]);
    l.set_size(WidgetKind::Rates, WidgetSize::Half);
    l.set_size(WidgetKind::DnsLookups, WidgetSize::Half);
    l.toggle_size(WidgetKind::TopApps);
    let rows: Vec<Vec<WidgetKind>> = l
        .rows()
        .iter()
        .map(|r| r.iter().map(|w| w.kind).collect())
        .collect();
    assert_eq!(
        rows,
        [
            vec![WidgetKind::Rates, WidgetKind::DnsLookups],
            vec![WidgetKind::Graph],
            vec![WidgetKind::TopApps],
        ]
    );
    l.toggle_size(WidgetKind::DnsLookups);
    let first: Vec<_> = l.rows()[0].iter().map(|w| w.kind).collect();
    assert_eq!(
        first,
        [WidgetKind::Rates],
        "a lone half widget keeps its row"
    );
}

/// R-CC-02: the layout is saved and comes back; a damaged file gives the default.
#[test]
fn r_cc_02_layout_persists() {
    let dir = tempfile::tempdir().expect("dir");
    let file = LayoutFile(dir.path().join("sub/control-center.json"));
    assert_eq!(file.load(), WidgetLayout::default(), "missing file");
    let mut l = WidgetLayout::default();
    l.remove(WidgetKind::Rates);
    l.toggle_size(WidgetKind::Graph);
    file.save(&l).expect("save");
    assert_eq!(file.load(), l);
    std::fs::write(&file.0, "{ nonsense").expect("write");
    assert_eq!(file.load(), WidgetLayout::default());
}

/// R-CC-02: duplicates in a saved file are dropped, so each widget shows at most once.
#[test]
fn r_cc_02_loaded_layout_has_no_duplicates() {
    let dir = tempfile::tempdir().expect("dir");
    let file = LayoutFile(dir.path().join("cc.json"));
    std::fs::write(
        &file.0,
        r#"{"widgets":[{"kind":"Graph","size":"Full"},{"kind":"Graph","size":"Half"}]}"#,
    )
    .expect("write");
    assert_eq!(kinds(&file.load()), [WidgetKind::Graph]);
}
