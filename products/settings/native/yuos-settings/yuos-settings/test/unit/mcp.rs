use super::*;

#[test]
fn page_catalog_has_unique_ids_supported_by_default_cli() {
    use clap::{CommandFactory, Parser};
    let command = crate::Args::command();
    let mut ids = std::collections::HashSet::new();
    for (id, label, hint) in PAGES {
        assert!(ids.insert(id));
        assert!(!label.is_empty() && !hint.is_empty());
        assert!(command.get_subcommands().any(|command| command.get_name() == *id), "{id}");
        assert!(crate::Args::try_parse_from(["yuos-settings", id]).is_ok(), "{id}");
    }
    assert_eq!(ids.len(), 32);
    for page in ["accessibility-magnifier", "dock-applet", "panel-applet"] {
        assert!(valid_page(page), "{page}");
    }
    for page in ["--help", "users;id", "../users", "", "settings://wireless"] {
        assert!(!valid_page(page), "{page}");
    }
}
