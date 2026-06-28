# Roadmap
- [] Add support for adding labels to math
- [] Add multidocument support
- [] Fix the failed tests
- Add syntax for
    - [] adding labels to math

## Multidocument
- The lexer to recognize . inside an @-reference as a separator (right now read_ident already accepts identifier characters but . isn't in the is_alphanumeric() || '_' || '-' set — so @good_document.newtons_second_law currently lexes as At("good_document") followed by a stray . that falls through to read_text, then Ident-like text for the rest. This needs an actual lexer change, not just semantic-pass logic.)
- The AST's Ref to carry an optional document-qualifier: Ref { document: Option<String>, label: String, resolved: Option<...> }.
- The semantic pass to either (a) only resolve unqualified refs and leave qualified ones for a later cross-document pass, or (b) actually have access to other documents' symbol tables at resolve time — which means something upstream of semantic::resolve needs to load and pre-resolve sibling documents, turning single-document resolution into multi-document resolution. That's a bigger architectural change than anything we've done so far: resolve() currently takes one ast::Document and knows nothing about any other file existing.

