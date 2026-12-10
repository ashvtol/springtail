//! Empty states (R-UI-14): what's missing, and the next step where there is one.

use crate::monitor::view_model::SidebarItem;

/// A button offered by an empty state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyAction {
    ClearSearch,
    ShowAllConnections,
}

impl EmptyAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::ClearSearch => "Clear Search",
            Self::ShowAllConnections => "Show All Connections",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmptyState {
    pub title: String,
    pub body: String,
    pub action: Option<EmptyAction>,
}

fn state(title: &str, body: String, action: Option<EmptyAction>) -> EmptyState {
    EmptyState {
        title: title.to_owned(),
        body,
        action,
    }
}

/// The connection list with no rows: a search that matched nothing, no favourites yet,
/// capture that couldn't start (`status` says why), or simply no traffic yet.
pub fn connections(sidebar: SidebarItem, query: &str, status: Option<&str>) -> EmptyState {
    if !query.is_empty() {
        return state(
            "No Matches",
            format!(
                "No connection matches “{query}”. Try fewer words, or a token such as app:, host: or since:1h."
            ),
            Some(EmptyAction::ClearSearch),
        );
    }
    if let Some(status) = status {
        let mut body = status.trim().to_owned();
        if !body.ends_with('.') {
            body.push('.');
        }
        return state("Can't Show Connections", body, None);
    }
    if sidebar == SidebarItem::Favourites {
        return state(
            "No Favourites Yet",
            "Select an app, domain or host and press ⌘D to star it. Starred items are listed here."
                .into(),
            Some(EmptyAction::ShowAllConnections),
        );
    }
    state(
        "No Connections Yet",
        "Connections appear here as apps on this Mac use the network.".into(),
        None,
    )
}

pub fn inspector() -> EmptyState {
    state(
        "No Selection",
        "Select a connection to see its details.".into(),
        None,
    )
}

pub fn history() -> EmptyState {
    state(
        "No Traffic",
        "No traffic was recorded in this period. Choose a longer period to look further back."
            .into(),
        None,
    )
}
