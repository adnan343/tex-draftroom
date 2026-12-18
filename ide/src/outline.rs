use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutlineItem {
    pub title: String,
    pub line: usize,
    pub nested: bool,
    pub index_label: String,
}

/// Single-pass O(N) LaTeX outline extractor for `\chapter`, `\section`,
/// `\subsection`, and `\subsubsection`. Zero regex, zero formatting overhead.
pub fn extract_outline(source: &str) -> Vec<OutlineItem> {
    let mut items = Vec::with_capacity(32);
    let mut top_index: usize = 0;
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;
    let mut line_num = 1usize;

    while pos < len {
        let line_start = pos;
        // Skip leading spaces/tabs
        while pos < len && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
            pos += 1;
        }
        if pos < len && bytes[pos] == b'\\' {
            let rest = &bytes[pos + 1..];
            let (cmd_len, nested) = if rest.starts_with(b"section") {
                (7, false)
            } else if rest.starts_with(b"subsection") {
                (10, true)
            } else if rest.starts_with(b"subsubsection") {
                (13, true)
            } else if rest.starts_with(b"chapter") {
                (7, false)
            } else {
                (0, false)
            };

            if cmd_len > 0 {
                let mut cur = pos + 1 + cmd_len;
                if cur < len && bytes[cur] == b'*' {
                    cur += 1;
                }
                if cur < len && bytes[cur] == b'[' {
                    while cur < len && bytes[cur] != b']' && bytes[cur] != b'\n' {
                        cur += 1;
                    }
                    if cur < len && bytes[cur] == b']' {
                        cur += 1;
                    }
                }
                if cur < len && bytes[cur] == b'{' {
                    cur += 1;
                    let title_start = cur;
                    while cur < len && bytes[cur] != b'}' && bytes[cur] != b'\n' {
                        cur += 1;
                    }
                    if cur < len && bytes[cur] == b'}' && cur > title_start {
                        let title = source[title_start..cur].trim_end_matches('\r');
                        if !title.is_empty() {
                            let index_label = if nested {
                                String::from("·")
                            } else {
                                top_index += 1;
                                if top_index < 10 {
                                    let mut s = String::with_capacity(2);
                                    s.push('0');
                                    s.push((b'0' + top_index as u8) as char);
                                    s
                                } else {
                                    top_index.to_string()
                                }
                            };
                            items.push(OutlineItem {
                                title: title.to_string(),
                                line: line_num,
                                nested,
                                index_label,
                            });
                        }
                    }
                }
            }
        }
        // Fast advance to next newline
        let _ = line_start;
        while pos < len && bytes[pos] != b'\n' {
            pos += 1;
        }
        if pos < len {
            pos += 1;
        }
        line_num += 1;
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_sections_and_nested_subsections() {
        let doc = r#"\documentclass{article}
\begin{document}
\section{Study design}
Some text.
  \subsection*[Short]{Field notes}
\subsubsection{Sensors}
% \section{Commented out}
\chapter{Appendix}
\end{document}
"#;
        let items = extract_outline(doc);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].title, "Study design");
        assert_eq!(items[0].line, 3);
        assert!(!items[0].nested);
        assert_eq!(items[0].index_label, "01");

        assert_eq!(items[1].title, "Field notes");
        assert_eq!(items[1].line, 5);
        assert!(items[1].nested);
        assert_eq!(items[1].index_label, "·");

        assert_eq!(items[2].title, "Sensors");
        assert_eq!(items[2].line, 6);
        assert!(items[2].nested);

        assert_eq!(items[3].title, "Appendix");
        assert_eq!(items[3].line, 8);
        assert!(!items[3].nested);
        assert_eq!(items[3].index_label, "02");
    }
}
