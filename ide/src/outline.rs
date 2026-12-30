use std::borrow::Cow;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    pub title: String,
    pub line: usize,
    pub nested: bool,
    pub index_label: Cow<'static, str>,
}

const TOP_LABELS: [&str; 100] = [
    "00", "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12", "13", "14",
    "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29",
    "30", "31", "32", "33", "34", "35", "36", "37", "38", "39", "40", "41", "42", "43", "44",
    "45", "46", "47", "48", "49", "50", "51", "52", "53", "54", "55", "56", "57", "58", "59",
    "60", "61", "62", "63", "64", "65", "66", "67", "68", "69", "70", "71", "72", "73", "74",
    "75", "76", "77", "78", "79", "80", "81", "82", "83", "84", "85", "86", "87", "88", "89",
    "90", "91", "92", "93", "94", "95", "96", "97", "98", "99",
];

#[inline]
fn format_top_index(n: usize) -> Cow<'static, str> {
    if n < TOP_LABELS.len() {
        return Cow::Borrowed(TOP_LABELS[n]);
    }
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    let mut v = n;
    while v > 0 {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    let s = std::str::from_utf8(&buf[i..]).unwrap_or("");
    Cow::Owned(String::from(s))
}

/// Single-pass SIMD-accelerated O(N) LaTeX outline extractor for `\chapter`,
/// `\section`, `\subsection`, and `\subsubsection`. Zero regex.
pub fn extract_outline(source: &str) -> Vec<OutlineItem> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut items = Vec::with_capacity((len / 256).clamp(32, 1024));
    let mut top_index: usize = 0;
    let mut pos = 0usize;
    let mut line_num = 1usize;

    while pos < len {
        // Fast path: check first byte before whitespace scan
        let b0 = bytes[pos];
        if b0 == b'\\' || b0 == b' ' || b0 == b'\t' {
            let mut cur = pos;
            while cur < len && (bytes[cur] == b' ' || bytes[cur] == b'\t') {
                cur += 1;
            }
            if cur + 8 < len && bytes[cur] == b'\\' {
                let rest = &bytes[cur + 1..];
                let (cmd_len, nested) = match rest[0] {
                    b's' => {
                        if rest.starts_with(b"section") {
                            (7, false)
                        } else if rest.starts_with(b"subsection") {
                            (10, true)
                        } else if rest.starts_with(b"subsubsection") {
                            (13, true)
                        } else {
                            (0, false)
                        }
                    }
                    b'c' => {
                        if rest.starts_with(b"chapter") {
                            (7, false)
                        } else {
                            (0, false)
                        }
                    }
                    _ => (0, false),
                };

                if cmd_len > 0 {
                    cur += 1 + cmd_len;
                    if cur < len && bytes[cur] == b'*' {
                        cur += 1;
                    }
                    if cur < len && bytes[cur] == b'[' {
                        if let Some(off) = memchr::memchr2(b']', b'\n', &bytes[cur..]) {
                            cur += off;
                            if bytes[cur] == b']' {
                                cur += 1;
                            }
                        } else {
                            cur = len;
                        }
                    }
                    if cur < len && bytes[cur] == b'{' {
                        cur += 1;
                        let title_start = cur;
                        if let Some(off) = memchr::memchr2(b'}', b'\n', &bytes[cur..]) {
                            cur += off;
                            if bytes[cur] == b'}' && cur > title_start {
                                let title = source[title_start..cur].trim_end_matches('\r');
                                if !title.is_empty() {
                                    let index_label = if nested {
                                        Cow::Borrowed("·")
                                    } else {
                                        top_index += 1;
                                        format_top_index(top_index)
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
            }
            pos = cur;
        }

        // SIMD scan to next newline
        match memchr::memchr(b'\n', &bytes[pos..]) {
            Some(nl) => {
                pos += nl + 1;
                line_num += 1;
            }
            None => break,
        }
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
