#[cfg(test)]
mod env_type_tests {
    use super::*;
    use parser::ast::EnvType;

    #[test]
    fn summary_type_name_is_snake_case() {
        assert_eq!(EnvType::Summary.type_name(), "summary");
    }

    #[test]
    fn summary_display_name_is_capitalised() {
        assert_eq!(EnvType::Summary.display_name(), "Summary");
    }

    #[test]
    fn summary_is_distinct_from_other_env_types() {
        assert_ne!(EnvType::Summary, EnvType::Example);
        assert_ne!(EnvType::Summary, EnvType::Definition);
        assert_ne!(EnvType::Summary, EnvType::DeepDive);
    }

    #[test]
    fn summary_type_name_is_unique_across_variants() {
        let names = [
            EnvType::Definition.type_name(),
            EnvType::DeepDive.type_name(),
            EnvType::Example.type_name(),
            EnvType::Summary.type_name(),
        ];
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len());
    }
}


#[cfg(test)]
mod summary_semantic_tests {

    #[test]
    fn summary_with_body_is_valid() {
        let doc = parser::parser::parse("#summary[Key takeaways.]").unwrap();
        let resolved = parser::semantic::resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn summary_with_title_and_label_is_valid() {
        let doc = parser::parser::parse(r#"#summary(title: "Recap", label: "ch1-sum")[Key takeaways.]"#).unwrap();
        let resolved = parser::semantic::resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn summary_without_body_is_an_error() {
        let doc = parser::parser::parse(r#"#summary(title: "Recap")"#).unwrap();
        let resolved = parser::semantic::resolve(doc);
        assert!(resolved.errors.iter().any(|e| e.message.contains("requires a body")));
    }

    #[test]
    fn summary_unknown_argument_is_an_error() {
        let doc = parser::parser::parse(r#"#summary(kind: "lemma")[x]"#).unwrap();
        let resolved = parser::semantic::resolve(doc);
        assert!(resolved.errors.iter().any(|e| e.message.contains("unknown argument")));
    }

    #[test]
    fn summary_label_is_registered_in_symbol_table() {
        let doc = parser::parser::parse(r#"#summary(label: "ch1-sum")[Recap]"#).unwrap();
        let resolved = parser::semantic::resolve(doc);
        assert!(resolved.symbol_table.keys().any(|k| k.0 == "ch1-sum"));
    }

    #[test]
    fn ref_to_summary_resolves_forward() {
        let doc = parser::parser::parse("See @ch1-sum\n\n#summary(label: \"ch1-sum\")[Recap]").unwrap();
        let resolved = parser::semantic::resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn duplicate_summary_labels_are_reported() {
        let doc = parser::parser::parse(
            "#summary(label: \"dup\")[a]\n\n#summary(label: \"dup\")[b]"
        ).unwrap();
        let resolved = parser::semantic::resolve(doc);
        assert!(resolved.errors.iter().any(|e| e.message.contains("duplicate label")));
    }
}



#[cfg(test)]
mod summary_lowering_tests {

    fn lowered(src: &str) -> parser::ast::Document {
        parser::lower::lower_document(parser::parser::parse(src).unwrap()).expect("should lower")
    }

    #[test]
    fn summary_lowers_to_env_block() {
        let doc = lowered("#summary[Key takeaways.]");
        match &doc.body[0] {
            parser::ast::Block::EnvCommon(env) => {
                assert_eq!(env.t, parser::ast::EnvType::Summary);
                assert!(env.title.is_none());
                assert!(env.label.is_none());
                assert!(!env.body.is_empty());
            }
            other => panic!("expected Env, got {:?}", other),
        }
    }

    #[test]
    fn summary_title_and_label_captured() {
        let doc = lowered(r#"#summary(title: "Recap", label: ch1-sum)[Body]"#);
        match &doc.body[0] {
            parser::ast::Block::EnvCommon(env) => {
                assert_eq!(env.title, Some(vec![parser::ast::Inline::Text("Recap".into())]));
                assert_eq!(env.label.as_ref().map(|l| l.0.as_str()), Some("ch1-sum"));
            }
            other => panic!("expected Env, got {:?}", other),
        }
    }

    #[test]
    fn summary_without_body_errors() {
        let doc = parser::parser::parse(r#"#summary(title: "Recap")"#).unwrap();
        let err = parser::lower::lower_document(doc).unwrap_err();
        assert!(err.message.contains("requires a body"));
    }

    #[test]
    fn summary_with_multiple_bodies_errors() {
        let doc = parser::parser::parse("#summary[a][b]").unwrap();
        let err = parser::lower::lower_document(doc).unwrap_err();
        assert!(err.message.contains("single body"));
    }

    #[test]
    fn summary_nested_in_another_func_call_is_lowered() {
        let doc = lowered("#func_call[\n#summary[inner]\n]");
        match &doc.body[0] {
            parser::ast::Block::FuncCall(fc) => {
                let inner = &fc.bodies.as_ref().unwrap()[0][0];
                assert!(matches!(inner, parser::ast::Block::EnvCommon(e) if e.t == parser::ast::EnvType::Summary));
            }
            other => panic!("expected FuncCall, got {:?}", other),
        }
    }
}