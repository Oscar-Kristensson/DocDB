use crate::ast::{self, Block};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OutlineEntry {
    pub level: u8,
    pub title: String,
    pub id: String,
    /// Index of the top-level block containing the heading.
    pub block: usize,
}

/// All headings in document order.
pub fn build_outline(blocks: &[Block]) -> Vec<OutlineEntry> {
    let mut out = Vec::new();
    for (top, block) in blocks.iter().enumerate() {
        collect(block, top, &mut out);
    }
    out
}

/// Nesting depth of each entry. Skipped levels (h1 -> h3) only indent one step.
pub fn depths(entries: &[OutlineEntry]) -> Vec<usize> {
    let mut stack: Vec<u8> = Vec::new();
    entries
        .iter()
        .map(|e| {
            while stack.last().is_some_and(|&level| level >= e.level) {
                stack.pop();
            }
            stack.push(e.level);
            stack.len() - 1
        })
        .collect()
}

fn collect(block: &Block, top: usize, out: &mut Vec<OutlineEntry>) {
    let children: Vec<&Vec<Block>> = match block {
        Block::Heading(h) => {
            if let Some(id) = &h.id {
                out.push(OutlineEntry {
                    level: h.level,
                    title: ast::inlines_to_plain_text(&h.body).trim().to_string(),
                    id: id.0.clone(),
                    block: top,
                });
            }
            return;
        }
        Block::EnvCommon(e) => vec![&e.body],
        Block::Note(n) => vec![&n.body],
        Block::List(l) => l.items.iter().collect(),
        Block::Table(t) => t.rows.iter().flatten().collect(),
        Block::FuncCall(fc) => fc.bodies.iter().flatten().collect(),
        _ => return,
    };
    for child in children.into_iter().flatten() {
        collect(child, top, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline_of(source: &str) -> Vec<OutlineEntry> {
        let doc = crate::parser::parse(source).expect("source should parse");
        build_outline(&crate::semantic::resolve(doc).body)
    }

    #[test]
    fn skipped_levels_indent_one_step() {
        let o = outline_of("#h1[A]\n\n#h3[B]\n\n#h2[C]");
        assert_eq!(depths(&o), vec![0, 1, 1]);
    }

    #[test]
    fn title_is_plain_text() {
        assert_eq!(outline_of("#h1[Hello *world*]")[0].title, "Hello world");
    }

    #[test]
    fn duplicate_titles_get_unique_ids() {
        let o = outline_of("#h1[A]\n\n#h1[A]");
        assert_ne!(o[0].id, o[1].id);
    }

    #[test]
    fn nested_heading_is_included() {
        let o = outline_of("#deep_dive(label: \"dd\")[\n#h2[Inner]\n]");
        assert_eq!(o[0].title, "Inner");
        assert_eq!(o[0].block, 0);
    }

    #[test]
    fn block_index_counts_all_top_level_blocks() {
        let heading = crate::parser::parse("#h1[A]").unwrap();
        let mut blocks = vec![Block::Paragraph(vec![]); 80];
        blocks.extend(crate::semantic::resolve(heading).body);
        assert_eq!(build_outline(&blocks)[0].block, 80);
    }

    #[test]
    fn no_headings_gives_empty_outline() {
        assert!(outline_of("Just text").is_empty());
    }
}
