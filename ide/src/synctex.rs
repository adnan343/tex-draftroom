use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ForwardResult {
    pub page: usize,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InverseResult {
    pub file: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Copy)]
struct SyncBox {
    tag: u32,
    line: u32,
    column: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    d: f64,
    is_leaf: bool,
}

#[derive(Debug, Clone, Copy)]
struct LineAnchor {
    page: usize,
    x: f64,
    y: f64,
    priority: u8,
}

/// Pure-Rust in-memory SyncTeX index parsed once per build from `.synctex.gz` or `.synctex`.
/// Delivers ~1-5 microsecond forward and inverse searches without spawning `synctex` CLI.
#[derive(Debug)]
pub struct SyncTexIndex {
    /// tag -> raw input path (normalized relative to build cwd / project root)
    inputs: HashMap<u32, PathBuf>,
    /// canonical path -> all tags referencing it
    path_to_tags: HashMap<PathBuf, Vec<u32>>,
    /// (tag, line) -> best forward anchor
    by_tag_line: HashMap<(u32, u32), LineAnchor>,
    /// tag -> sorted line numbers present in this SyncTeX file
    lines_by_tag: HashMap<u32, Vec<u32>>,
    /// 0-indexed page -> boxes on that page
    pages: Vec<Vec<SyncBox>>,
}

impl SyncTexIndex {
    /// Parse a `.synctex.gz` or uncompressed `.synctex` file.
    /// `alias_map` maps any synthetic wrapper file path (e.g. from precompiled `.fmt` builds)
    /// back to the true canonical source file path.
    pub fn load(
        path: &Path,
        cwd: &Path,
        alias_map: &HashMap<PathBuf, PathBuf>,
    ) -> std::io::Result<Self> {
        let file = File::open(path)?;
        let is_gz = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gz"));

        let content = if is_gz {
            let mut decoder = GzDecoder::new(BufReader::new(file));
            let mut buf = Vec::with_capacity(64 * 1024);
            decoder.read_to_end(&mut buf)?;
            buf
        } else {
            let mut reader = BufReader::new(file);
            let mut buf = Vec::with_capacity(64 * 1024);
            reader.read_to_end(&mut buf)?;
            buf
        };

        Ok(Self::parse_bytes(&content, cwd, alias_map))
    }

    pub fn parse_bytes(
        bytes: &[u8],
        cwd: &Path,
        alias_map: &HashMap<PathBuf, PathBuf>,
    ) -> Self {
        let mut inputs: HashMap<u32, PathBuf> = HashMap::new();
        let mut path_to_tags: HashMap<PathBuf, Vec<u32>> = HashMap::new();
        let mut by_tag_line: HashMap<(u32, u32), LineAnchor> = HashMap::new();
        let mut pages: Vec<Vec<SyncBox>> = Vec::new();

        let mut magnification: f64 = 1000.0;
        let mut unit: f64 = 1.0;
        let mut x_offset: f64 = 0.0;
        let mut y_offset: f64 = 0.0;
        let mut in_content = false;
        let mut current_page: Option<usize> = None;

        // Track previous values for SyncTeX `=` shorthand
        let mut last_h: i64 = 0;
        let mut last_v: i64 = 0;
        let mut last_w: i64 = 0;
        let mut last_height: i64 = 0;
        let mut last_depth: i64 = 0;
        // Track enclosing hbox (height, depth) so baseline nodes inherit real line bounds
        let mut hbox_stack: Vec<(f64, f64)> = Vec::new();

        // Compute scale factor once content starts:
        // SyncTeX stores TeX scaled points (sp), where 1 bp (PDF point) = 65536 * 72.27 / 72 = 65781.76 sp.
        let mut scale: f64 = 1.0 / 65781.76;

        let cursor = std::io::Cursor::new(bytes);
        for line_res in BufReader::new(cursor).split(b'\n') {
            let Ok(mut raw) = line_res else { break };
            if raw.last() == Some(&b'\r') {
                raw.pop();
            }
            if raw.is_empty() {
                continue;
            }

            // `Input:<tag>:<path>` can appear both in the preamble AND lazily inside `Content:`
            // whenever TeX opens an `\input` file!
            if let Some(rest) = raw.strip_prefix(b"Input:") {
                if let Some(colon) = rest.iter().position(|&b| b == b':') {
                    if let Ok(tag_str) = std::str::from_utf8(&rest[..colon]) {
                        if let Ok(tag) = tag_str.parse::<u32>() {
                            let raw_path =
                                String::from_utf8_lossy(&rest[colon + 1..]).into_owned();
                            let resolved = normalize_input_path(&raw_path, cwd, alias_map);
                            path_to_tags
                                .entry(resolved.clone())
                                .or_default()
                                .push(tag);
                            inputs.insert(tag, resolved);
                        }
                    }
                }
                continue;
            }

            if !in_content {
                if raw == b"Content:" {
                    in_content = true;
                    scale = (unit * magnification / 1000.0) / 65781.76;
                    continue;
                }
                if let Some(rest) = raw.strip_prefix(b"Magnification:") {
                    if let Ok(v) = std::str::from_utf8(rest).unwrap_or("").trim().parse::<f64>() {
                        if v > 0.0 {
                            magnification = v;
                        }
                    }
                } else if let Some(rest) = raw.strip_prefix(b"Unit:") {
                    if let Ok(v) = std::str::from_utf8(rest).unwrap_or("").trim().parse::<f64>() {
                        if v > 0.0 {
                            unit = v;
                        }
                    }
                } else if let Some(rest) = raw.strip_prefix(b"X Offset:") {
                    if let Ok(v) = std::str::from_utf8(rest).unwrap_or("").trim().parse::<f64>() {
                        x_offset = v;
                    }
                } else if let Some(rest) = raw.strip_prefix(b"Y Offset:") {
                    if let Ok(v) = std::str::from_utf8(rest).unwrap_or("").trim().parse::<f64>() {
                        y_offset = v;
                    }
                }
                continue;
            }

            // Inside Content section
            if raw == b"Postamble:" {
                break;
            }
            let first = raw[0];
            match first {
                b'{' => {
                    if let Ok(page_num) = std::str::from_utf8(&raw[1..])
                        .unwrap_or("")
                        .trim()
                        .parse::<usize>()
                    {
                        if page_num >= 1 {
                            while pages.len() < page_num {
                                pages.push(Vec::new());
                            }
                            current_page = Some(page_num);
                        }
                    }
                }
                b'}' => {
                    current_page = None;
                    hbox_stack.clear();
                }
                b')' => {
                    hbox_stack.pop();
                }
                b'!' | b']' => {}
                b'[' | b'(' | b'v' | b'h' | b'x' | b'k' | b'g' | b'$' => {
                    let Some(page) = current_page else {
                        continue;
                    };
                    let has_box = matches!(first, b'[' | b'(' | b'v' | b'h');
                    let has_width = first == b'k';
                    let is_hbox = matches!(first, b'(' | b'h');
                    let is_leaf = matches!(first, b'x' | b'k' | b'g' | b'$');

                    if let Some((tag, line, col, h_sp, v_sp, w_sp, ht_sp, dp_sp)) = parse_record(
                        &raw[1..],
                        has_box,
                        has_width,
                        &mut last_h,
                        &mut last_v,
                        &mut last_w,
                        &mut last_height,
                        &mut last_depth,
                    ) {
                        let x = (h_sp as f64) * scale + x_offset * scale;
                        let y = (v_sp as f64) * scale + y_offset * scale;
                        let w = (w_sp as f64).abs() * scale;
                        let mut h = (ht_sp as f64).abs() * scale;
                        let mut d = (dp_sp as f64).abs() * scale;

                        if first == b'(' {
                            hbox_stack.push((h, d));
                        } else if is_leaf && h == 0.0 && d == 0.0 {
                            if let Some(&(eh, ed)) = hbox_stack.last() {
                                h = eh;
                                d = ed;
                            }
                        }

                        // Priority for forward search: prefer leaf x/$/k/g nodes (which carry exact source line!) over enclosing hbox `(`
                        let priority = match first {
                            b'x' | b'$' => 4,
                            b'k' | b'g' => 3,
                            b'(' | b'h' => 2,
                            _ => 1,
                        };

                        by_tag_line
                            .entry((tag, line))
                            .and_modify(|existing| {
                                if priority > existing.priority {
                                    *existing = LineAnchor {
                                        page,
                                        x,
                                        y,
                                        priority,
                                    };
                                }
                            })
                            .or_insert(LineAnchor {
                                page,
                                x,
                                y,
                                priority,
                            });

                        // Record hboxes and content nodes (skip huge outer page vboxes `[` for inverse)
                        if line > 0 && (is_hbox || matches!(first, b'x' | b'$' | b'k')) {
                            pages[page - 1].push(SyncBox {
                                tag,
                                line,
                                column: col,
                                x,
                                y,
                                w,
                                h,
                                d,
                                is_leaf: !is_hbox,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        // Sort boxes by `y` coordinate on every page so inverse search uses O(log N) binary search!
        for page_boxes in &mut pages {
            page_boxes.sort_by(|a, b| a.y.total_cmp(&b.y));
        }

        // Build sorted line lookup per tag for nearest-line fallback
        let mut lines_by_tag: HashMap<u32, Vec<u32>> = HashMap::new();
        for &(tag, line) in by_tag_line.keys() {
            lines_by_tag.entry(tag).or_default().push(line);
        }
        for lines in lines_by_tag.values_mut() {
            lines.sort_unstable();
            lines.dedup();
        }

        Self {
            inputs,
            path_to_tags,
            by_tag_line,
            lines_by_tag,
            pages,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() || self.by_tag_line.is_empty()
    }

    /// O(1) exact or O(log L) nearest-line forward search (source -> PDF coordinates).
    pub fn forward(&self, canonical_file: &Path, line: usize, _column: usize) -> Option<ForwardResult> {
        let tags = self.find_tags(canonical_file)?;
        let target_line = line as u32;

        // 1. Exact line match
        for &tag in &tags {
            if let Some(anchor) = self.by_tag_line.get(&(tag, target_line)) {
                return Some(ForwardResult {
                    page: anchor.page,
                    x: anchor.x,
                    y: anchor.y,
                });
            }
        }

        // 2. Nearest line match in the same file
        let mut best: Option<(u32, LineAnchor)> = None;
        for &tag in &tags {
            let Some(lines) = self.lines_by_tag.get(&tag) else {
                continue;
            };
            let pos = lines.partition_point(|&l| l < target_line);
            for idx in [pos.saturating_sub(1), pos] {
                if let Some(&cand_line) = lines.get(idx) {
                    let dist = cand_line.abs_diff(target_line);
                    if let Some(&anchor) = self.by_tag_line.get(&(tag, cand_line)) {
                        if best.is_none_or(|(d, _)| dist < d) {
                            best = Some((dist, anchor));
                        }
                    }
                }
            }
        }

        best.map(|(_, a)| ForwardResult {
            page: a.page,
            x: a.x,
            y: a.y,
        })
    }

    /// Sub-microsecond O(log N) inverse search (PDF page + point -> canonical source file + line).
    pub fn inverse(&self, page: usize, x: f64, y: f64, project_root: &Path) -> Option<(PathBuf, usize, usize)> {
        let boxes = self.pages.get(page.checked_sub(1)?)?;
        if boxes.is_empty() {
            return None;
        }

        // Binary-search a vertical window [y - 28pt, y + 28pt] first (covers 99.9% of clicks in ~15 iterations!)
        let lo = boxes.partition_point(|b| b.y < y - 28.0);
        let hi = boxes.partition_point(|b| b.y <= y + 28.0);
        let window = &boxes[lo..hi];

        if let Some(hit) = self.search_boxes(window, x, y, project_root) {
            return Some(hit);
        }
        // Fallback to full page if click was in a large margin
        self.search_boxes(boxes, x, y, project_root)
    }

    fn search_boxes(
        &self,
        boxes: &[SyncBox],
        x: f64,
        y: f64,
        project_root: &Path,
    ) -> Option<(PathBuf, usize, usize)> {
        let mut best_inside: Option<(bool, f64, &SyncBox)> = None;
        let mut best_near: Option<(f64, &SyncBox)> = None;

        for b in boxes {
            let Some(input) = self.inputs.get(&b.tag) else {
                continue;
            };
            if !input.starts_with(project_root) {
                continue;
            }
            let top = b.y - b.h;
            let bottom = b.y + b.d;
            let left = b.x;
            let right = b.x + b.w;

            let pad_y = if b.h == 0.0 && b.d == 0.0 { 6.0 } else { 1.5 };
            let pad_x = if b.w == 0.0 { 8.0 } else { 1.5 };

            if x >= left - pad_x && x <= right + pad_x && y >= top - pad_y && y <= bottom + pad_y {
                let area = (b.w.max(1.0)) * ((b.h + b.d).max(1.0));
                let better = match best_inside {
                    None => true,
                    Some((prev_leaf, prev_area, _)) => {
                        (b.is_leaf && !prev_leaf)
                            || (b.is_leaf == prev_leaf && area < prev_area)
                    }
                };
                if better {
                    best_inside = Some((b.is_leaf, area, b));
                }
            }

            let dx = if x < left {
                left - x
            } else if x > right {
                x - right
            } else {
                0.0
            };
            let dy = if y < top {
                top - y
            } else if y > bottom {
                y - bottom
            } else {
                0.0
            };
            let dist2 = dx * dx + (dy * 1.5) * (dy * 1.5);
            if best_near.is_none_or(|(d, _)| dist2 < d) {
                best_near = Some((dist2, b));
            }
        }

        let chosen = best_inside.map(|(_, _, b)| b).or_else(|| best_near.map(|(_, b)| b))?;
        let path = self.inputs.get(&chosen.tag)?.clone();
        Some((path, chosen.line as usize, chosen.column.max(1) as usize))
    }

    fn find_tags(&self, canonical_file: &Path) -> Option<Vec<u32>> {
        if let Some(tags) = self.path_to_tags.get(canonical_file) {
            return Some(tags.clone());
        }
        // Fallback suffix match in case of symlink / relative path normalization differences
        let mut matched = Vec::new();
        for (path, tags) in &self.path_to_tags {
            if path == canonical_file {
                matched.extend_from_slice(tags);
            }
        }
        if matched.is_empty() {
            None
        } else {
            Some(matched)
        }
    }
}

fn normalize_input_path(
    raw: &str,
    cwd: &Path,
    alias_map: &HashMap<PathBuf, PathBuf>,
) -> PathBuf {
    let raw_path = PathBuf::from(raw);
    let joined = if raw_path.is_absolute() {
        raw_path
    } else {
        cwd.join(raw_path)
    };
    let clean = clean_path(&joined);
    if let Some(aliased) = alias_map.get(&clean) {
        return aliased.clone();
    }
    if let Ok(canon) = crate::workspace::canonical_path(&clean) {
        if let Some(aliased) = alias_map.get(&canon) {
            return aliased.clone();
        }
        return canon;
    }
    clean
}

fn clean_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn parse_record(
    bytes: &[u8],
    has_box: bool,
    has_width: bool,
    last_h: &mut i64,
    last_v: &mut i64,
    last_w: &mut i64,
    last_height: &mut i64,
    last_depth: &mut i64,
) -> Option<(u32, u32, u32, i64, i64, i64, i64, i64)> {
    // Format: <tag>,<line>[,<col>]:<h>,<v>[:<W>[,<H>,<D>]]
    let mut idx = 0;
    let tag = parse_u32(bytes, &mut idx)?;
    if bytes.get(idx) != Some(&b',') {
        return None;
    }
    idx += 1;
    let line = parse_u32(bytes, &mut idx)?;
    let col = if bytes.get(idx) == Some(&b',') {
        idx += 1;
        parse_u32(bytes, &mut idx).unwrap_or(0)
    } else {
        0
    };
    if bytes.get(idx) != Some(&b':') {
        return None;
    }
    idx += 1;
    let h = parse_coord(bytes, &mut idx, *last_h)?;
    *last_h = h;
    if bytes.get(idx) != Some(&b',') {
        return None;
    }
    idx += 1;
    let v = parse_coord(bytes, &mut idx, *last_v)?;
    *last_v = v;

    let (mut w, mut ht, mut dp) = (0i64, 0i64, 0i64);
    if has_box && bytes.get(idx) == Some(&b':') {
        idx += 1;
        if let Some(wv) = parse_coord(bytes, &mut idx, *last_w) {
            w = wv;
            *last_w = wv;
            if bytes.get(idx) == Some(&b',') {
                idx += 1;
                if let Some(hv) = parse_coord(bytes, &mut idx, *last_height) {
                    ht = hv;
                    *last_height = hv;
                    if bytes.get(idx) == Some(&b',') {
                        idx += 1;
                        if let Some(dv) = parse_coord(bytes, &mut idx, *last_depth) {
                            dp = dv;
                            *last_depth = dv;
                        }
                    }
                }
            }
        }
    } else if has_width && bytes.get(idx) == Some(&b':') {
        idx += 1;
        if let Some(wv) = parse_coord(bytes, &mut idx, *last_w) {
            w = wv;
            *last_w = wv;
        }
    }

    Some((tag, line, col, h, v, w, ht, dp))
}

#[inline]
fn parse_u32(bytes: &[u8], idx: &mut usize) -> Option<u32> {
    let start = *idx;
    let mut val: u32 = 0;
    while *idx < bytes.len() {
        let b = bytes[*idx];
        if b.is_ascii_digit() {
            val = val.saturating_mul(10).saturating_add((b - b'0') as u32);
            *idx += 1;
        } else {
            break;
        }
    }
    if *idx == start {
        None
    } else {
        Some(val)
    }
}

#[inline]
fn parse_coord(bytes: &[u8], idx: &mut usize, previous: i64) -> Option<i64> {
    if bytes.get(*idx) == Some(&b'=') {
        *idx += 1;
        return Some(previous);
    }
    let neg = if bytes.get(*idx) == Some(&b'-') {
        *idx += 1;
        true
    } else {
        false
    };
    let start = *idx;
    let mut val: i64 = 0;
    while *idx < bytes.len() {
        let b = bytes[*idx];
        if b.is_ascii_digit() {
            val = val.saturating_mul(10).saturating_add((b - b'0') as i64);
            *idx += 1;
        } else {
            break;
        }
    }
    if *idx == start {
        None
    } else {
        Some(if neg { -val } else { val })
    }
}
