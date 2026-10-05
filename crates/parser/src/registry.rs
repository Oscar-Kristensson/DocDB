use crate::ast::{self, DocDBError};
use serde::Serialize;
use std::collections::HashMap;
// ═════════════════════════════════════════════════════════════════════════════
// Public result types
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SemanticError {
    pub message: String,
    /// Best-effort location info. Filled in where we have a ast::NodeId to attach to;
    /// None for errors discovered before an id exists (e.g. unknown function name).
    pub node_id: Option<ast::NodeId>,
}

impl SemanticError {
    pub fn new(message: impl Into<String>) -> Self {
        SemanticError {
            message: message.into(),
            node_id: None,
        }
    }

    pub fn at(message: impl Into<String>, node_id: ast::NodeId) -> Self {
        SemanticError {
            message: message.into(),
            node_id: Some(node_id),
        }
    }
}

impl ast::DocDBError for SemanticError {
    fn get_printable_message(&self) -> String {
        let node_string = match &self.node_id {
            Some(value) => format!("at node {}", value.0),
            None => String::new(),
        };

        format!("SemanticError: {} {}", self.message, node_string)
    }
}

/// The result of running the semantic pass: the same ast::Block/Inline tree the
/// parser produced, now with `id`/`label`/`resolved` fields populated, plus
/// the index of every referenceable label and whatever problems were found
/// along the way. Errors are collected, not fatal — a document with
/// unresolved refs still comes back fully walked and otherwise usable.
#[derive(Debug)]
pub struct ResolvedDocument {
    pub body: Vec<ast::Block>,
    pub symbol_table: HashMap<ast::NodeId, ast::NodeId>,
    pub errors: Vec<SemanticError>,
}

impl ResolvedDocument {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn print_errors(&self) {
        for error in &self.errors {
            eprintln!("{}", error.get_printable_message())
        }
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Function registry
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ValueType {
    Str,
    Int,
    Float,
    Bool,
    Content,
}

#[derive(Debug, Clone, Copy)]
pub struct ParamSpec {
    pub name: &'static str,
    pub ty: ValueType,
    pub required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BodyRequirement {
    Required,
    Optional,
    Forbidden,
}

#[derive(Debug, Clone, Copy)]
pub struct FuncSignature {
    pub params: &'static [ParamSpec],
    pub requires_body: BodyRequirement,
    /// Whether this function introduces a referenceable node (gets a ast::NodeId
    /// and participates in the symbol table), e.g. #figure, #h1..#h6.
    pub referenceable: bool,
}

/// The set of known functions and the shape of arguments/body they accept.
/// Headings (#h1..#h6) are handled separately since they're a dedicated
/// Block variant rather than a FuncCall, but they follow the same labeling
/// rule (auto-slug unless `label:` is given).
pub fn func_registry() -> HashMap<&'static str, FuncSignature> {
    const STR: ValueType = ValueType::Str;

    let mut m: HashMap<&'static str, FuncSignature> = HashMap::new();

    m.insert(
        "figure",
        FuncSignature {
            params: &[
                ParamSpec {
                    name: "caption",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "label",
                    ty: STR,
                    required: false,
                },
            ],
            requires_body: BodyRequirement::Required,
            referenceable: true,
        },
    );

    m.insert(
        "figure_img",
        FuncSignature {
            params: &[
                ParamSpec {
                    name: "caption",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "src",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "height",
                    ty: ValueType::Int,
                    required: false,
                },
            ],
            requires_body: BodyRequirement::Forbidden,
            referenceable: true,
        },
    );

    m.insert(
        "note",
        FuncSignature {
            params: &[ParamSpec {
                name: "type",
                ty: STR,
                required: false,
            }],
            requires_body: BodyRequirement::Optional,
            referenceable: false,
        },
    );

    m.insert(
        "code",
        FuncSignature {
            params: &[ParamSpec {
                name: "language",
                ty: STR,
                required: false,
            }],
            requires_body: BodyRequirement::Optional,
            referenceable: false,
        },
    );

    m.insert(
        "link",
        FuncSignature {
            params: &[ParamSpec {
                name: "target",
                ty: STR,
                required: true,
            }],
            requires_body: BodyRequirement::Optional,
            referenceable: false,
        },
    );

    // "kind" isn't type-checked as an enum here — value_matches_type only
    // knows Str/Int/Float/Bool/Content, so an invalid kind (e.g. "banana")
    // still passes semantic::validate_func_call's arg check and is only
    // caught later, in lower_theorem's parse_theorem_kind. That's a real gap
    // (a bad kind reports a lowering error instead of a semantic one) but
    // fixing it would mean either adding an Enum ValueType or special-casing
    // "kind" in validate_func_call — left as-is for now to keep the registry
    // generic.
    m.insert(
        "theorem",
        FuncSignature {
            params: &[
                ParamSpec {
                    name: "kind",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "title",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "label",
                    ty: STR,
                    required: false,
                },
            ],
            requires_body: BodyRequirement::Required,
            referenceable: true,
        },
    );


    m.insert(
        "deep_dive",
        FuncSignature {
            params: &[
                ParamSpec {
                    name: "title",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "label",
                    ty: STR,
                    required: false,
                },
            ],
            requires_body: BodyRequirement::Required,
            referenceable: true,
        },
    );


    m.insert(
        "example",
        FuncSignature {
            params: &[
                ParamSpec {
                    name: "title",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "label",
                    ty: STR,
                    required: false,
                },
            ],
            requires_body: BodyRequirement::Required,
            referenceable: true,
        },
    );

    m.insert(
        "summary",
        FuncSignature {
            params: &[
                ParamSpec {
                    name: "title",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "label",
                    ty: STR,
                    required: false,
                },
            ],
            requires_body: BodyRequirement::Required,
            referenceable: true,
        },
    );

    m.insert(
        "definition",
        FuncSignature {
            params: &[
                ParamSpec {
                    name: "term",
                    ty: STR,
                    required: false,
                },
                ParamSpec {
                    name: "label",
                    ty: STR,
                    required: false,
                },
            ],
            requires_body: BodyRequirement::Required,
            referenceable: true,
        },
    );

    m.insert(
        "concept",
        FuncSignature {
            params: &[
                ParamSpec {
                    name: "label",
                    ty: STR,
                    required: false,
                },
            ],
            requires_body: BodyRequirement::Required,
            referenceable: true,
        },
    );

    m
}
