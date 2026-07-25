# Roadmap
## Short term
- ☐ Add multidocument support
    - ☐ add an include function
    - ✅ multidocument book support
- ☐ Improve debugging
    - ☐ Make error line-numbers accurate

- ☐ Implement components
    - ✅ Lists
    - ☐ Code (inline and block)
    - ☐ Figures, images etc
    - ☐ Interactable code
    - ☐ Test your knowledge boxes
    - ☐ User checklist
    - ☐ Bibliography with references etc
    - ☐ Advanced equations
    - ☐ Reusable components

- ☐ Project management commands
    - ✅ Create project
    - ✅ Create book
    - ☐ Add a check that prevents the output path from being the same as the project path


- Add syntax for
    - ✅ adding labels to math

- ☐ WebViewer
    - ☐ Create/find a library for interactive tables/diagrams
    

## Longer term
While anything on the roadmap is subject to change, the features under long term are only proposed and there is a high lieklihood that the feature may never be implementet.

- ☐ More efficient binary encoding
- ☐ Paid access
    - ☐ Dynamic server with sign in support
- ☐ (AI?) Search with indexing
- ☐ Questions
    - ☐ Auto generated questions

- ☐ Interactive simulations
    - ☐ Cross-platform rendering engine (with svg as a target among others)
 

- ☐ AI integration with BYO API key
    - ☐ AI indexing






## Multidocument
- The lexer to recognize . inside an @-reference as a separator (right now read_ident already accepts identifier characters but . isn't in the is_alphanumeric() || '_' || '-' set — so @good_document.newtons_second_law currently lexes as At("good_document") followed by a stray . that falls through to read_text, then Ident-like text for the rest. This needs an actual lexer change, not just semantic-pass logic.)
- The AST's Ref to carry an optional document-qualifier: Ref { document: Option<String>, label: String, resolved: Option<...> }.
- The semantic pass to either (a) only resolve unqualified refs and leave qualified ones for a later cross-document pass, or (b) actually have access to other documents' symbol tables at resolve time — which means something upstream of semantic::resolve needs to load and pre-resolve sibling documents, turning single-document resolution into multi-document resolution. That's a bigger architectural change than anything we've done so far: resolve() currently takes one ast::Document and knows nothing about any other file existing.

