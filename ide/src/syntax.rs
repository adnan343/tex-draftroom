use eframe::egui::text::LayoutJob;
use eframe::egui::{FontId, TextFormat};

use crate::theme::Palette;

/// Single-pass O(N) LaTeX syntax highlighter producing an `egui::text::LayoutJob`.
/// Zero regex, fast ASCII scanning, matches TeX Draftroom's palette.
pub fn highlight_latex(
    text: &str,
    is_latex: bool,
    palette: &Palette,
    wrap_width: f32,
    font_size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font = FontId::monospace(font_size);

    let plain = TextFormat {
        font_id: font.clone(),
        color: palette.ink,
        ..Default::default()
    };

    if !is_latex || text.is_empty() {
        job.append(text, 0.0, plain);
        return job;
    }

    job.text.reserve(text.len());
    job.sections.reserve((text.len() / 16).min(4096));

    let cmd_fmt = TextFormat {
        font_id: font.clone(),
        color: palette.syntax_command,
        ..Default::default()
    };
    let comment_fmt = TextFormat {
        font_id: font.clone(),
        color: palette.muted,
        italics: true,
        ..Default::default()
    };
    let math_fmt = TextFormat {
        font_id: font.clone(),
        color: palette.syntax_string,
        ..Default::default()
    };
    let num_fmt = TextFormat {
        font_id: font.clone(),
        color: palette.syntax_number,
        ..Default::default()
    };
    let punct_fmt = TextFormat {
        font_id: font.clone(),
        color: palette.syntax_punctuation,
        ..Default::default()
    };
    let name_fmt = TextFormat {
        font_id: font,
        color: palette.syntax_name,
        ..Default::default()
    };

    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_math = false;
    let mut after_env_cmd = false;

    while i < len {
        let b = bytes[i];
        match b {
            b'%' => {
                let start = i;
                i = match memchr::memchr(b'\n', &bytes[i..]) {
                    Some(nl) => i + nl,
                    None => len,
                };
                job.append(&text[start..i], 0.0, comment_fmt.clone());
            }
            b'\\' => {
                let start = i;
                i += 1;
                if i < len {
                    if bytes[i].is_ascii_alphabetic() {
                        while i < len && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'*') {
                            i += 1;
                        }
                    } else if bytes[i] < 0x80 {
                        i += 1;
                    } else {
                        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
                        i += ch_len;
                    }
                }
                let tok = &text[start..i];
                after_env_cmd = matches!(
                    tok,
                    "\\begin"
                        | "\\end"
                        | "\\usepackage"
                        | "\\documentclass"
                        | "\\RequirePackage"
                        | "\\input"
                        | "\\include"
                        | "\\cite"
                        | "\\ref"
                        | "\\label"
                );
                if tok == "\\(" {
                    in_math = true;
                } else if tok == "\\)" {
                    in_math = false;
                }
                job.append(tok, 0.0, cmd_fmt.clone());
            }
            b'$' => {
                let start = i;
                i += 1;
                if i < len && bytes[i] == b'$' {
                    i += 1;
                }
                in_math = !in_math;
                job.append(&text[start..i], 0.0, math_fmt.clone());
            }
            b'{' | b'}' | b'[' | b']' | b'&' => {
                let start = i;
                i += 1;
                job.append(&text[start..i], 0.0, punct_fmt.clone());
                if b == b'{' && after_env_cmd {
                    let arg_start = i;
                    while i < len && !matches!(bytes[i], b'}' | b'\n' | b'\\') {
                        i += 1;
                    }
                    if i > arg_start {
                        job.append(&text[arg_start..i], 0.0, name_fmt.clone());
                    }
                    after_env_cmd = false;
                } else if b != b'[' {
                    after_env_cmd = false;
                }
            }
            b'0'..=b'9' => {
                let start = i;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                let fmt = if in_math { &math_fmt } else { &num_fmt };
                job.append(&text[start..i], 0.0, fmt.clone());
            }
            _ => {
                let start = i;
                if b < 0x80 {
                    i += 1;
                } else {
                    i += text[i..].chars().next().map_or(1, char::len_utf8);
                }
                while i < len {
                    let cur = bytes[i];
                    if cur < 0x80 {
                        if matches!(
                            cur,
                            b'%' | b'\\' | b'$' | b'{' | b'}' | b'[' | b']' | b'&' | b'0'..=b'9'
                        ) {
                            break;
                        }
                        i += 1;
                    } else {
                        // Valid UTF-8 continuation/lead bytes cannot be any ASCII delimiter
                        i += 1;
                    }
                }
                if bytes[start] != b' ' && bytes[start] != b'\t' {
                    after_env_cmd = false;
                }
                let fmt = if in_math { &math_fmt } else { &plain };
                job.append(&text[start..i], 0.0, fmt.clone());
            }
        }
    }

    job
}
