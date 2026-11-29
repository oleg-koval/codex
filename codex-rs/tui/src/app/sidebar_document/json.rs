use std::collections::HashSet;

use ratatui::text::Span;

use crate::terminal_hyperlinks::HyperlinkLine;
use crate::terminal_hyperlinks::TerminalHyperlink;

const MAX_VISIBLE_LINES: usize = 10_000;

#[derive(Debug)]
pub(super) struct JsonPreview {
    pub(super) source: String,
    pub(super) raw_available: bool,
    // Opening and closing token indices. A zero marks tokens without children.
    ends: Vec<usize>,
    tokens: Vec<std::ops::Range<usize>>,
    expanded: HashSet<usize>,
}

impl JsonPreview {
    pub(super) fn parse(source: String) -> Result<Self, String> {
        // Validate before using structural tokens. Preserve duplicate keys, number spellings and
        // string escapes by formatting tokens from the original bytes.
        if serde_json::from_str::<serde::de::IgnoredAny>(&source).is_err() {
            return Err(source);
        }
        let tokens = tokens(&source);
        let mut ends = vec![0; tokens.len()];
        let mut stack = Vec::new();
        let mut expanded = HashSet::new();
        for (index, range) in tokens.iter().enumerate() {
            match &source[range.clone()] {
                "{" | "[" => {
                    if stack.is_empty() {
                        expanded.insert(index);
                    }
                    if stack.len() == 128 {
                        return Err(source);
                    }
                    stack.push(index);
                }
                "}" | "]" => {
                    if let Some(start) = stack.pop()
                        && index > start + 1
                    {
                        ends[start] = index;
                    }
                }
                _ => {}
            }
        }
        let limit = super::MAX_JSON_SOURCE_LINES;
        let raw_available = source.lines().take(limit + 1).count() <= limit;
        Ok(Self {
            source,
            raw_available,
            ends,
            tokens,
            expanded,
        })
    }

    pub(super) fn toggle(&mut self, index: usize) -> bool {
        if self.ends.get(index).is_none_or(|end| *end == 0) {
            return false;
        }
        if !self.expanded.remove(&index) {
            self.expanded.insert(index);
        }
        true
    }

    pub(super) fn display(&self) -> JsonDisplay {
        let mut display = JsonDisplay {
            source: String::new(),
            folds: Vec::new(),
        };
        let mut index = 0;
        let mut depth: usize = 0;
        let mut row = 0;
        let mut start = true;
        while index < self.tokens.len() && row < MAX_VISIBLE_LINES {
            let token = &self.source[self.tokens[index].clone()];
            let closes_nonempty = matches!(token, "}" | "]")
                && !matches!(&self.source[self.tokens[index - 1].clone()], "{" | "[");
            if closes_nonempty {
                depth -= 1;
                if !start {
                    display.source.push('\n');
                    start = true;
                    row += 1;
                    if row == MAX_VISIBLE_LINES {
                        break;
                    }
                }
            }
            if start {
                display.source.push_str(&" ".repeat(depth * 2));
            }
            start = false;
            display.source.push_str(token);
            let end = self.ends[index];
            if end != 0 {
                let expanded = self.expanded.contains(&index);
                display.folds.push((row, index, expanded));
                if expanded {
                    depth += 1;
                    start = true;
                } else {
                    display.source.push_str("…");
                    display
                        .source
                        .push_str(&self.source[self.tokens[end].clone()]);
                    index = end;
                }
            } else if token == "," {
                start = true;
            } else if token == ":" {
                display.source.push(' ');
            }
            if start {
                display.source.push('\n');
                row += 1;
            }
            index += 1;
        }
        if index < self.tokens.len() {
            display
                .source
                .push_str("… Preview limited to 10,000 visible lines");
        }
        display
    }
}

fn tokens(source: &str) -> Vec<std::ops::Range<usize>> {
    let mut offsets = source.char_indices().peekable();
    let mut tokens = Vec::new();
    while let Some((start, ch)) = offsets.next() {
        match ch {
            ' ' | '\n' | '\r' | '\t' => continue,
            '"' => {
                while let Some((_, ch)) = offsets.next() {
                    if ch == '\\' {
                        offsets.next();
                    } else if ch == '"' {
                        break;
                    }
                }
            }
            '{' | '}' | '[' | ']' | ',' | ':' => {}
            _ => {
                while offsets.peek().is_some_and(|(_, ch)| {
                    !matches!(ch, ' ' | '\n' | '\r' | '\t' | ',' | ']' | '}')
                }) {
                    offsets.next();
                }
            }
        }
        tokens.push(start..offsets.peek().map_or(source.len(), |(end, _)| *end));
    }
    tokens
}

#[derive(Debug)]
pub(super) struct JsonDisplay {
    source: String,
    folds: Vec<(usize, usize, bool)>,
}

impl JsonDisplay {
    pub(super) fn lines(&self) -> Vec<HyperlinkLine> {
        let mut folds = self.folds.iter().peekable();
        crate::render::highlight::highlight_code_to_lines(&self.source, "json")
            .into_iter()
            .enumerate()
            .map(|(row, mut line)| {
                if let Some(&&(fold_row, id, expanded)) = folds.peek()
                    && fold_row == row
                {
                    folds.next();
                    let glyph = if expanded { "▾ " } else { "▸ " };
                    line.spans
                        .insert(0, Span::styled(glyph, crate::style::secondary_text_style()));
                    let mut line = HyperlinkLine::new(line);
                    line.hyperlinks.push(TerminalHyperlink::json_fold(0..1, id));
                    line
                } else {
                    line.spans.insert(0, Span::raw("  "));
                    HyperlinkLine::new(line)
                }
            })
            .collect()
    }

    pub(super) fn offset_of(&self, fold: usize) -> usize {
        let Some((preceding_folds, (row, _, _))) = self
            .folds
            .iter()
            .enumerate()
            .find(|(_, (_, id, _))| *id == fold)
        else {
            return 0;
        };
        let preceding_bytes = self
            .source
            .lines()
            .take(*row)
            .map(|line| line.len() + 3)
            .sum::<usize>();
        preceding_bytes + preceding_folds * ("▾ ".len() - 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_large_json_without_losing_keys_tokens_or_escapes() {
        let source = format!(
            r#"{{"a":{{"name":"x\"}}","n":12345678901234567890,"n":1e+1}},"items":[{}null]}}"#,
            "0,\n".repeat(10_001)
        );
        let mut json = JsonPreview::parse(source).expect("valid JSON");
        let display = json.display();
        assert!(display.source.contains(r#""a": {…},"#));
        assert!(display.source.contains(r#""items": […]"#));
        assert!(
            display
                .lines()
                .iter()
                .any(|line| !line.hyperlinks.is_empty())
        );
        assert!(json.toggle(display.folds[1].1));
        let display = json.display();
        assert!(display.source.contains(r#""name": "x\"}","#));
        assert!(display.source.contains(r#""n": 12345678901234567890,"#));
        assert!(display.source.contains(r#""n": 1e+1"#));
        assert!(json.toggle(display.folds[2].1));
        assert!(
            json.display()
                .source
                .ends_with("… Preview limited to 10,000 visible lines")
        );
        assert!(JsonPreview::parse("{invalid}".to_owned()).is_err());
    }
}
