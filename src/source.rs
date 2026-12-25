//! Text with line numbers.

/// The text of a file and where its lines begin.
#[derive(Debug)]
pub struct Source {
    text: String,
    starts: Vec<usize>,
}

impl Source {
    /// Takes the bytes of a file. Bytes that are not UTF-8 are replaced, which
    /// no name of a variable survives.
    pub fn new(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
            .into_owned();
        let breaks = memchr::memchr_iter(b'\n', text.as_bytes()).map(|at| at + 1);
        let starts = std::iter::once(0).chain(breaks).collect();
        Self { text, starts }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The line, counted from 1, that the byte at `offset` is on.
    pub fn line(&self, offset: usize) -> u32 {
        let line = self.starts.partition_point(|start| *start <= offset);
        u32::try_from(line).unwrap_or(u32::MAX)
    }

    pub(crate) fn longest_line(&self) -> usize {
        let ends = self.starts.iter().skip(1).copied().chain([self.text.len()]);
        let lengths = self.starts.iter().zip(ends).map(|(start, end)| end - start);
        lengths.max().unwrap_or_default()
    }

    /// How far the byte at `offset` is from the start of its line.
    pub(crate) fn column(&self, offset: usize) -> usize {
        let line = self.starts.partition_point(|start| *start <= offset);
        offset - self.starts[line - 1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_lines_from_one() {
        let source = Source::new(b"\xef\xbb\xbfab\n\ncd");
        assert_eq!(source.text(), "ab\n\ncd");
        let lines: Vec<u32> = (0..6).map(|offset| source.line(offset)).collect();
        assert_eq!(lines, [1, 1, 1, 2, 3, 3]);
        assert_eq!(source.column(5), 1);
        assert_eq!(source.longest_line(), 3);
    }

    #[test]
    fn accepts_bytes_that_are_not_text() {
        assert_eq!(Source::new(b"\xff\xfe\n").line(9), 2);
        assert_eq!(Source::new(b"").line(0), 1);
    }
}
