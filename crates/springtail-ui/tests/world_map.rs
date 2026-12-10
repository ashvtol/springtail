//! S6-T5: the world map of where traffic goes (R-MAP-01, R-MAP-02).

use springtail_core::geo::{CountryCode, GeoInfo};
use springtail_ui::monitor::fixtures::{conn, small};
use springtail_ui::monitor::map::{
    LatLon, MapModel, World, arc_points, home_from_zone_tab, project,
};
use springtail_ui::monitor::view_model::{MonitorViewModel, RowKind};

const ZONE_TAB: &str = "\
# comment
GB\t+513030-0000731\tEurope/London
US\t+340308-1181434\tAmerica/Los_Angeles\tPacific
SG\t+0117+10351\tAsia/Singapore
";

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// R-MAP-01: the bundled map has land outlines and a point for each country, small ones too.
#[test]
fn r_map_01_bundled_world_has_land_and_countries() {
    let w = World::bundled();
    assert!(w.land().len() > 100, "land outlines: {}", w.land().len());
    for code in ["US", "GB", "FR", "NO", "SG", "HK", "IE"] {
        assert!(
            w.country_point(CountryCode::parse(code).expect("code"))
                .is_some(),
            "{code} has a point"
        );
    }
    let sg = w
        .country_point(CountryCode::parse("SG").expect("code"))
        .expect("SG");
    assert!(close(sg.lat, 1.37) && close(sg.lon, 103.82));
}

/// R-MAP-01: longitude maps left to right, latitude top to bottom; polar areas are cut off.
#[test]
fn r_map_01_projection() {
    let (x, _) = project(LatLon { lat: 0., lon: 0. });
    assert!(close(x, 0.5));
    assert!(close(
        project(LatLon {
            lat: 0.,
            lon: -180.
        })
        .0,
        0.
    ));
    assert!(close(project(LatLon { lat: 0., lon: 180. }).0, 1.));
    assert!(close(project(LatLon { lat: 84., lon: 0. }).1, 0.));
    assert!(close(project(LatLon { lat: -58., lon: 0. }).1, 1.));
    assert!(
        close(project(LatLon { lat: -89., lon: 0. }).1, 1.),
        "clamped"
    );
}

/// R-MAP-01: the user's location comes from the time zone's entry in the system zone table.
#[test]
fn r_map_01_home_from_time_zone() {
    let london = home_from_zone_tab(ZONE_TAB, "Europe/London").expect("London");
    assert!(
        close(london.lat, 51.508) && close(london.lon, -0.125),
        "{london:?}"
    );
    let la = home_from_zone_tab(ZONE_TAB, "America/Los_Angeles").expect("LA");
    assert!(close(la.lat, 34.052) && close(la.lon, -118.243), "{la:?}");
    let sg = home_from_zone_tab(ZONE_TAB, "Asia/Singapore").expect("SG");
    assert!(close(sg.lat, 1.283) && close(sg.lon, 103.85), "{sg:?}");
    assert!(home_from_zone_tab(ZONE_TAB, "Mars/Olympus").is_none());
    assert!(home_from_zone_tab("XX\tgarbage\tBad/Zone\n", "Bad/Zone").is_none());
}

/// R-MAP-01: one point per location, sized by traffic; connections without a location
/// are counted, not drawn.
#[test]
fn r_map_01_destinations_grouped_and_sized() {
    let us1 = conn(
        Some("Safari"),
        None,
        "140.82.112.6",
        443,
        Some("US"),
        (1000, 0),
    );
    let us2 = conn(
        Some("Mail"),
        None,
        "17.42.251.41",
        993,
        Some("US"),
        (3000, 0),
    );
    let sg = conn(Some("Slack"), None, "1.1.1.1", 443, Some("SG"), (100, 0));
    let nowhere = conn(Some("Slack"), None, "10.0.0.1", 443, None, (50, 0));
    let all = [&us1, &us2, &sg, &nowhere];
    let model = MapModel::build(&all, None, World::bundled(), None);
    assert_eq!(model.destinations.len(), 2);
    assert_eq!(model.unplaced, 1);
    let first = &model.destinations[0];
    assert_eq!(first.label, "US");
    assert_eq!(first.bytes, 4000);
    assert_eq!(first.connections, 2);
    assert!(
        first.radius > model.destinations[1].radius,
        "bigger traffic, bigger point"
    );
    assert!(
        model.destinations.iter().all(|d| d.highlighted),
        "nothing selected"
    );
}

/// R-MAP-01: a city-level location, when known, is used instead of the country's point.
#[test]
fn r_map_01_city_coordinates_win_over_country() {
    let mut c = conn(
        Some("Safari"),
        None,
        "140.82.112.6",
        443,
        Some("US"),
        (1000, 0),
    );
    c.geo = GeoInfo {
        country: CountryCode::parse("US"),
        asn: None,
        city: Some("Seattle".into()),
        coordinates: Some((47.6, -122.3)),
    };
    let model = MapModel::build(&[&c], None, World::bundled(), None);
    let d = &model.destinations[0];
    assert_eq!(d.label, "Seattle, US");
    assert!(close(d.at.lat, 47.6) && close(d.at.lon, -122.3));
}

/// R-MAP-01: arcs run from home to each point and bow upward.
#[test]
fn r_map_01_arc_bows_between_points() {
    let a = LatLon {
        lat: 51.5,
        lon: -0.1,
    };
    let b = LatLon {
        lat: 40.7,
        lon: -74.0,
    };
    let pts = arc_points(a, b, 16);
    assert_eq!(pts.len(), 17);
    let (pa, pb) = (project(a), project(b));
    assert!(close(pts[0].0, pa.0) && close(pts[0].1, pa.1));
    assert!(close(pts[16].0, pb.0) && close(pts[16].1, pb.1));
    let mid_straight = (pa.1 + pb.1) / 2.;
    assert!(
        pts[8].1 < mid_straight - 0.01,
        "arc rises above the straight line"
    );
}

/// R-MAP-02: with a selection, only its destinations are highlighted.
#[test]
fn r_map_02_selection_highlights_only_its_destinations() {
    let us = conn(
        Some("Safari"),
        None,
        "140.82.112.6",
        443,
        Some("US"),
        (1000, 0),
    );
    let ie = conn(
        Some("Mail"),
        None,
        "17.42.251.41",
        993,
        Some("IE"),
        (3000, 0),
    );
    let model = MapModel::build(&[&us, &ie], Some(&[&ie]), World::bundled(), None);
    let lit: Vec<_> = model
        .destinations
        .iter()
        .filter(|d| d.highlighted)
        .map(|d| d.label.as_str())
        .collect();
    assert_eq!(lit, ["IE"]);
}

/// R-MAP-02: selecting an app row selects all of that app's connections for the map.
#[test]
fn r_map_02_selected_group_gives_its_connections() {
    let mut vm = MonitorViewModel::new(Default::default());
    vm.apply_snapshot(&small());
    assert_eq!(vm.connections_in_view().len(), vm.connection_count());
    assert!(vm.selected_connections().is_none(), "nothing selected");
    let safari = vm
        .rows()
        .iter()
        .find(|r| {
            r.kind == RowKind::Group(springtail_ui::monitor::view_model::Dimension::App)
                && r.label == "Safari"
        })
        .expect("Safari row")
        .id;
    vm.select(Some(safari));
    let picked = vm.selected_connections().expect("selection");
    assert!(!picked.is_empty());
    assert!(
        picked
            .iter()
            .all(|c| c.app.as_ref().is_some_and(|a| a.display_name == "Safari"))
    );
}
