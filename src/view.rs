//! The sign-in window.

use ruvi_plugin_sdk::protocol::{Span, Style, View, ViewKey};

/// Sent back by Ruvi when the user presses the key that opens the page.
pub const OPEN_PAGE: &str = "open";
/// Percent of the screen: 64 columns of a terminal with 80.
const WIDTH: u8 = 80;
const HEIGHT: u8 = 70;
/// Columns of the names on the left.
const NAMES: usize = 19;

/// What the sign-in gives, as told to the user before they type the code.
/// GitHub has no smaller permission for opening a pull request.
const FACTS: [(&str, &str); 6] = [
    ("This plugin can", "open, edit, close, comment on and"),
    ("", "approve pull requests"),
    ("Only in", "the repositories you pick on GitHub"),
    ("It can't", "merge, or push code"),
    ("The sign-in stays", "in this plugin. Ruvi's agents and"),
    ("", "other plugins can't read it"),
];

/// The window while GitHub waits for the code. `lost` says that the last
/// question to GitHub had no answer.
pub fn waiting(user_code: &str, lost: bool) -> View {
    let mut lines = vec![
        vec![],
        vec![
            span("Type this code on the page:  ", Style::Normal),
            span(user_code, Style::Brand),
        ],
        vec![span("github.com/login/device", Style::Accent)],
        vec![],
    ];
    lines.extend(FACTS.iter().map(|(name, fact)| {
        vec![
            span(&format!("{name:NAMES$}"), Style::Muted),
            span(fact, Style::Normal),
        ]
    }));
    let status = if lost {
        "Can't reach GitHub, trying again..."
    } else {
        "Waiting for GitHub..."
    };
    lines.extend([vec![], vec![span(status, Style::Warn)]]);
    View {
        title: Some("Sign in to GitHub".to_owned()),
        width: Some(WIDTH),
        height: Some(HEIGHT),
        lines,
        keys: vec![ViewKey {
            key: "o".to_owned(),
            action: OPEN_PAGE.to_owned(),
            desc: "open the page in the browser".to_owned(),
            ..ViewKey::default()
        }],
        ..View::default()
    }
}

fn span(text: &str, style: Style) -> Span {
    Span {
        text: text.to_owned(),
        style,
        bg: None,
    }
}
