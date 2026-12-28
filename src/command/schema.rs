use super::CommandPrimitive;
use crate::{
    kernel::{PropKind, PropSchema, PropSpec},
    lists::{ListFilter, SearchFilter},
};

impl CommandPrimitive {
    /// Option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("value", PropKind::String)
            .with("defaultValue", PropKind::String)
            .with("onValueChange", PropKind::Callback)
            .with("query", PropKind::String)
            .with("defaultQuery", PropKind::String)
            .with("onQueryChange", PropKind::Callback)
            .with("pages", PropKind::List)
            .with("defaultPages", PropKind::List)
            .with("onPagesChange", PropKind::Callback)
            .with("onAction", PropKind::Action)
            .with("pendingAnnouncement", PropKind::String)
            .with("items", PropKind::Value)
            .with("emptyItems", PropKind::Value)
            .with(
                "filter",
                PropSpec::Parse(|raw| {
                    Box::new(raw.map(|value| match value {
                        "false" => ListFilter::Off.into(),
                        "contains" => ListFilter::Contains.into(),
                        "startsWith" => ListFilter::StartsWith.into(),
                        _ => SearchFilter::Fuzzy,
                    }))
                }),
            )
            .with("autoHighlight", PropKind::Boolean)
            .with("loop", PropKind::Boolean)
            .with("status", PropKind::String)
            .with("onLoadMore", PropKind::Callback)
            .with("announcement", PropKind::Value)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod tests {
    use super::*;

    #[test]
    fn command_schema_distinguishes_page_paths_and_action_handlers() {
        let schema = CommandPrimitive::options();
        for name in ["pages", "defaultPages"] {
            assert!(matches!(
                schema.fields[name],
                PropSpec::Kind(PropKind::List)
            ));
        }
        assert!(matches!(
            schema.fields["onAction"],
            PropSpec::Kind(PropKind::Action)
        ));
        assert!(matches!(
            schema.fields["onPagesChange"],
            PropSpec::Kind(PropKind::Callback)
        ));
    }

    #[test]
    fn command_schema_filter_matches_the_attribute_and_defaults_to_fuzzy() {
        let schema = CommandPrimitive::options();
        let PropSpec::Parse(parse) = schema.fields["filter"] else {
            panic!("Command filter must use an attribute parser");
        };
        let read = |raw: Option<&str>| *parse(raw).downcast::<Option<SearchFilter>>().unwrap();
        assert!(read(None).is_none());
        assert!(matches!(
            read(Some("false")),
            Some(SearchFilter::List(ListFilter::Off))
        ));
        assert!(matches!(
            read(Some("contains")),
            Some(SearchFilter::List(ListFilter::Contains))
        ));
        assert!(matches!(
            read(Some("startsWith")),
            Some(SearchFilter::List(ListFilter::StartsWith))
        ));
        for raw in ["", "fuzzy", "unknown"] {
            assert!(matches!(read(Some(raw)), Some(SearchFilter::Fuzzy)));
        }
    }
}
