//! A YAML document as a tree that knows its lines.

use std::collections::HashMap;

use saphyr_parser::{Event, Parser, ScalarStyle};

/// Deeper files are refused, and so are files with more parts.
const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 500_000;
/// How many maps may be merged into one (`<<: *name`).
const MAX_MERGES: usize = 100;

#[derive(Debug, Default)]
pub(crate) struct Yaml {
    nodes: Vec<Node>,
    anchors: HashMap<usize, usize>,
    pub(crate) roots: Vec<usize>,
}

#[derive(Debug)]
struct Node {
    line: u32,
    content: Content,
}

#[derive(Debug)]
enum Content {
    Scalar {
        text: String,
        /// Whether the text begins on the line after the mark, as with `|`.
        is_block: bool,
    },
    Map(Vec<(usize, usize)>),
    List(Vec<usize>),
    Alias(usize),
}

#[derive(Debug, Clone, Copy, thiserror::Error, PartialEq, Eq)]
#[error("not valid YAML at line {line}")]
pub(crate) struct Invalid {
    pub(crate) line: u32,
}

/// One entry of a map.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry<'a> {
    pub(crate) key: &'a str,
    pub(crate) line: u32,
    pub(crate) value: usize,
    /// Whether it comes from another map, through `<<`.
    pub(crate) is_merged: bool,
}

/// A text in the document, with the line that it begins on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Scalar<'a> {
    pub(crate) text: &'a str,
    pub(crate) line: u32,
}

impl Yaml {
    pub(crate) fn parse(text: &str) -> Result<Self, Invalid> {
        Self::parse_strictly(text).or_else(|error| {
            // Docker and GitHub accept a closing bracket that is not indented
            // more than the key it belongs to, which the standard forbids.
            let is_closing = |line: &str| {
                let line = line.trim().trim_end_matches(',');
                matches!(line, "]" | "}")
            };
            if !text.lines().any(is_closing) {
                return Err(error);
            }
            let mut indented = String::with_capacity(text.len());
            for line in text.split_inclusive('\n') {
                if is_closing(line) {
                    indented.push_str(&" ".repeat(MAX_DEPTH));
                }
                indented.push_str(line);
            }
            Self::parse_strictly(&indented).map_err(|_| error)
        })
    }

    fn parse_strictly(text: &str) -> Result<Self, Invalid> {
        let mut yaml = Self::default();
        let mut open: Vec<(usize, Option<usize>)> = Vec::new();
        for event in Parser::new_from_str(text) {
            let (event, span) = event.map_err(|error| Invalid {
                line: number(error.marker().line()),
            })?;
            let line = number(span.start.line());
            let (content, anchor) = match event {
                Event::Scalar(text, style, anchor, _) => {
                    let content = Content::Scalar {
                        text: text.into_owned(),
                        is_block: matches!(style, ScalarStyle::Literal | ScalarStyle::Folded),
                    };
                    (content, anchor)
                }
                Event::MappingStart(anchor, _) => (Content::Map(Vec::new()), anchor),
                Event::SequenceStart(anchor, _) => (Content::List(Vec::new()), anchor),
                Event::Alias(anchor) => (Content::Alias(anchor), 0),
                Event::MappingEnd | Event::SequenceEnd => {
                    open.pop();
                    continue;
                }
                _ => continue,
            };
            let is_open = matches!(content, Content::Map(_) | Content::List(_));
            let node = yaml.nodes.len();
            if node >= MAX_NODES || open.len() >= MAX_DEPTH {
                return Err(Invalid { line });
            }
            yaml.nodes.push(Node { line, content });
            if anchor != 0 {
                yaml.anchors.insert(anchor, node);
            }
            yaml.attach(&mut open, node);
            if is_open {
                open.push((node, None));
            }
        }
        Ok(yaml)
    }

    fn attach(&mut self, open: &mut [(usize, Option<usize>)], node: usize) {
        let Some((parent, key)) = open.last_mut() else {
            self.roots.push(node);
            return;
        };
        match &mut self.nodes[*parent].content {
            Content::Map(entries) => match key.take() {
                Some(key) => entries.push((key, node)),
                None => *key = Some(node),
            },
            Content::List(items) => items.push(node),
            Content::Scalar { .. } | Content::Alias(_) => {}
        }
    }

    fn resolve(&self, node: usize) -> usize {
        match self.nodes[node].content {
            Content::Alias(anchor) => self.anchors.get(&anchor).copied().unwrap_or(node),
            _ => node,
        }
    }

    /// The entries of a map, with those that are merged into it. Nothing for
    /// another kind of node.
    pub(crate) fn entries(&self, node: usize) -> Vec<Entry<'_>> {
        let mut found = Vec::new();
        let mut waiting = vec![node];
        for count in 0..MAX_MERGES {
            let Some(node) = waiting.pop() else {
                break;
            };
            let Content::Map(entries) = &self.nodes[self.resolve(node)].content else {
                continue;
            };
            for (key, value) in entries {
                let Some(name) = self.scalar(*key) else {
                    continue;
                };
                if name.text != "<<" {
                    found.push(Entry {
                        key: name.text,
                        line: name.line,
                        value: *value,
                        is_merged: count > 0,
                    });
                    continue;
                }
                let merged = self.items(*value);
                waiting.extend(if merged.is_empty() {
                    std::slice::from_ref(value)
                } else {
                    merged
                });
            }
        }
        found
    }

    pub(crate) fn get(&self, node: usize, key: &str) -> Option<usize> {
        let entries = self.entries(node);
        entries
            .into_iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.value)
    }

    /// The items of a list. Nothing for another kind of node.
    pub(crate) fn items(&self, node: usize) -> &[usize] {
        match &self.nodes[self.resolve(node)].content {
            Content::List(items) => items,
            _ => &[],
        }
    }

    pub(crate) fn scalar(&self, node: usize) -> Option<Scalar<'_>> {
        let node = &self.nodes[self.resolve(node)];
        match &node.content {
            Content::Scalar { text, is_block } => Some(Scalar {
                text,
                line: node.line + u32::from(*is_block),
            }),
            _ => None,
        }
    }

    /// The texts in and below a node, without those that it only refers to.
    pub(crate) fn scalars_in(&self, node: usize) -> Vec<Scalar<'_>> {
        let mut found = Vec::new();
        let mut waiting = vec![node];
        while let Some(node) = waiting.pop() {
            match &self.nodes[node].content {
                Content::Map(entries) => waiting.extend(entries.iter().map(|(_, value)| *value)),
                Content::List(items) => waiting.extend(items),
                Content::Scalar { .. } => found.extend(self.scalar(node)),
                Content::Alias(_) => {}
            }
        }
        found
    }

    /// Every text in the document, keys included.
    pub(crate) fn scalars(&self) -> impl Iterator<Item = Scalar<'_>> {
        (0..self.nodes.len())
            .filter(|node| !matches!(self.nodes[*node].content, Content::Alias(_)))
            .filter_map(|node| self.scalar(node))
    }
}

fn number(line: usize) -> u32 {
    u32::try_from(line).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_lines_and_merges() {
        let text = "x: &a\n  B: 1\n\ny:\n  <<: *a\n  C: |\n    one\n    two\n  D: [e, f]\n";
        let yaml = Yaml::parse(text).unwrap();
        let y = yaml.get(yaml.roots[0], "y").unwrap();
        let entries = yaml.entries(y);
        let lines: Vec<_> = entries
            .iter()
            .map(|entry| (entry.key, entry.line))
            .collect();
        assert_eq!(lines, [("C", 6), ("D", 9), ("B", 2)]);
        let block = yaml.scalar(entries[0].value).unwrap();
        assert_eq!((block.text, block.line), ("one\ntwo\n", 7));
        assert_eq!(yaml.items(entries[1].value).len(), 2);
    }

    #[test]
    fn refuses_what_is_no_yaml_or_too_deep() {
        assert_eq!(Yaml::parse("a: [1\nb: }").unwrap_err().line, 2);
        assert!(Yaml::parse(&"[".repeat(100_000)).is_err());
        assert!(Yaml::parse(&"- ".repeat(100)).is_err());
    }

    #[test]
    fn accepts_a_closing_bracket_at_the_left() {
        let yaml = Yaml::parse("a:\n  b: [\n    c,\n  ]\n  d: e\n").unwrap();
        let a = yaml.get(yaml.roots[0], "a").unwrap();
        assert_eq!(yaml.entries(a)[1].line, 5);
    }

    #[test]
    fn a_merge_of_itself_ends() {
        let yaml = Yaml::parse("a: &a\n  <<: *a\n  B: 1\n").unwrap();
        let a = yaml.get(yaml.roots[0], "a").unwrap();
        assert!(yaml.entries(a).iter().all(|entry| entry.key == "B"));
    }
}
