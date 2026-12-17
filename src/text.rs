//! Text extraction with positions, plus the text model that search, selection
//! and copy are built on.
//!
//! `hayro` hands devices a `GlyphRun` for every shown string, with each glyph
//! already positioned by the text matrix. A tiny `Device` collects those runs
//! in page space (points, top-left origin, y down) and turns them into
//! per-character cells with bounding boxes. From there we synthesize word
//! spaces where the PDF only moved the pen, order the cells into lines, and
//! expose search, hit-testing and range geometry over the cell list.

use std::sync::OnceLock;

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, TransformExt, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Rect};

/// One character cell on a page, positioned in PDF points.
#[derive(Clone, Copy, Debug)]
pub struct TextCell {
    pub ch: char,
    /// Bounding box `[x0, y0, x1, y1]` in page points (top-left origin).
    pub rect: [f32; 4],
    /// Cells sharing a line id belong to the same visual line.
    pub line: u32,
}

/// Search switches shown in the floating search bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
}

/// Horizontal band of one visual line: its vertical extent and the inclusive
/// range of cells it owns. Kept in top-to-bottom order so hit testing can
/// binary-search it instead of scanning every cell.
#[derive(Clone, Copy, Debug)]
pub struct TextLine {
    pub y0: f32,
    pub y1: f32,
    pub first: u32,
    pub last: u32,
}

/// The extracted text of one page, in reading order.
pub struct PageText {
    pub cells: Vec<TextCell>,
    /// Lines in reading order, for binary-search hit testing.
    lines: Vec<TextLine>,
    /// Folded, lowercased, whitespace-collapsed text plus the map back to cell
    /// indices. Built on first search so ordinary reading and selection never
    /// pay the memory or CPU for a search index.
    hay: OnceLock<(Vec<char>, Vec<u32>)>,
    /// Case-preserving search index, likewise built on first use.
    hay_case: OnceLock<(Vec<char>, Vec<u32>)>,
}

impl PageText {
    /// Find every occurrence of `query`, case-insensitively. Whitespace in the
    /// query matches any whitespace run in the document, including line
    /// breaks, so a phrase can wrap across lines. Returned ranges are
    /// inclusive cell indices.
    #[cfg(test)]
    pub fn find(&self, query: &str) -> Vec<(u32, u32)> {
        let q = normalize_query(query, false);
        self.find_normalized(&q, SearchOptions::default())
    }

    /// Find every occurrence of an already-normalized query. Callers searching
    /// many pages for the same query normalize once instead of per page.
    pub fn find_normalized(&self, q: &[char], options: SearchOptions) -> Vec<(u32, u32)> {
        let index = if options.case_sensitive {
            self.hay_case
                .get_or_init(|| build_search_index(&self.cells, true))
        } else {
            self.hay
                .get_or_init(|| build_search_index(&self.cells, false))
        };
        let (hay, map) = (&index.0[..], &index.1[..]);
        if q.is_empty() || q.len() > hay.len() {
            return Vec::new();
        }
        let m = q.len();
        let first = q[0];
        let mut hits = Vec::new();
        let mut i = 0;
        while i + m <= hay.len() {
            if hay[i] == first && hay[i..i + m] == *q {
                let boundary_ok = if options.whole_word {
                    let before = i > 0 && is_word_char(hay[i - 1]);
                    let after = i + m < hay.len() && is_word_char(hay[i + m]);
                    let head = is_word_char(q[0]);
                    let tail = is_word_char(q[m - 1]);
                    (!head || !before) && (!tail || !after)
                } else {
                    true
                };
                if boundary_ok {
                    let a = map[i];
                    let b = map[i + m - 1];
                    hits.push((a.min(b), a.max(b)));
                }
                i += m.max(1);
            } else {
                i += 1;
            }
        }
        hits
    }

    /// A one-line context snippet around an inclusive cell range, plus the
    /// byte range inside the returned string that covers the match.
    pub fn snippet(&self, start: u32, end: u32, context: usize) -> (String, usize, usize) {
        let len = self.cells.len();
        if len == 0 {
            return (String::new(), 0, 0);
        }
        let last = len - 1;
        let a = start.min(end) as usize;
        let b = start.max(end) as usize;
        let lo = a.saturating_sub(context);
        let hi = (b + context).min(last);

        // Collapse whitespace into single spaces while remembering the cell
        // each character came from, so match byte offsets stay exact.
        let mut chars: Vec<(char, u32)> = Vec::new();
        for (index, cell) in self.cells.iter().enumerate().take(hi + 1).skip(lo) {
            let index_u = index as u32;
            if cell.ch == '\n' || cell.ch.is_whitespace() {
                if !chars.is_empty() && chars.last().is_some_and(|(c, _)| *c != ' ') {
                    chars.push((' ', index_u));
                }
            } else {
                chars.push((cell.ch, index_u));
            }
        }
        while chars.last().is_some_and(|(c, _)| *c == ' ') {
            chars.pop();
        }

        let prefix = lo > 0;
        let suffix = hi < last;
        let mut text = String::new();
        if prefix {
            text.push('…');
        }
        let a = a as u32;
        let b = b as u32;
        let mut match_start = None;
        let mut match_end = 0usize;
        for (ch, cell) in chars {
            if match_start.is_none() && cell >= a {
                match_start = Some(text.len());
            }
            text.push(ch);
            if cell <= b {
                match_end = text.len();
            }
        }
        if suffix {
            text.push('…');
        }
        let start = match_start.unwrap_or(0).min(text.len());
        let end = match_end.max(start).min(text.len());
        (text, start, end)
    }

    /// The text covered by an inclusive cell range, with line breaks preserved
    /// between lines and trailing spaces trimmed.
    pub fn text_range(&self, start: u32, end: u32) -> String {
        if self.cells.is_empty() {
            return String::new();
        }
        let last = self.cells.len() - 1;
        let a = start.min(end) as usize;
        let b = start.max(end) as usize;
        let mut raw = String::new();
        for cell in &self.cells[a.min(last)..=b.min(last)] {
            raw.push(cell.ch);
        }
        let mut out = String::with_capacity(raw.len());
        for (i, line) in raw.split('\n').enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(line.trim_end());
        }
        out.trim_end().to_string()
    }

    /// Cell index under a page-space point (points, top-left origin): the
    /// nearest line vertically, then the nearest cell horizontally. Lines and
    /// cells inside a line are both searched by binary search.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<u32> {
        if self.cells.is_empty() {
            return None;
        }
        if self.lines.is_empty() {
            return self.hit_test_linear(x, y);
        }
        let vertical = |line: &TextLine| -> f32 {
            if y < line.y0 {
                line.y0 - y
            } else if y > line.y1 {
                y - line.y1
            } else {
                0.0
            }
        };
        // First line whose bottom edge is below the pointer. The closest line
        // is either that one or the one immediately above it.
        let upper = self.lines.partition_point(|line| line.y1 < y);
        let mut candidates = [None, None];
        if upper < self.lines.len() {
            candidates[0] = Some(upper);
        }
        if upper > 0 {
            candidates[1] = Some(upper - 1);
        }
        let mut best_line: Option<(f32, usize)> = None;
        for candidate in candidates.into_iter().flatten() {
            let v = vertical(&self.lines[candidate]);
            if best_line.is_none_or(|(other, _)| v < other) {
                best_line = Some((v, candidate));
            }
        }
        let (best_v, line_index) = best_line?;
        let line = self.lines[line_index];
        let first = line.first as usize;
        let last = (line.last as usize).min(self.cells.len().saturating_sub(1));
        if first > last {
            return None;
        }
        // Cells inside a line are ordered left to right by their left edge.
        // Find the first one starting at or after `x`; the nearest cell is
        // that one or the previous one.
        let slice = &self.cells[first..=last];
        let at = slice.partition_point(|cell| cell.rect[0] < x);
        let mut best: Option<(f32, u32)> = None;
        for offset in [at.saturating_sub(1), at] {
            let Some(cell) = slice.get(offset) else {
                continue;
            };
            if cell.ch == '\n' {
                continue;
            }
            let [x0, y0, x1, y1] = cell.rect;
            let v = if y < y0 {
                y0 - y
            } else if y > y1 {
                y - y1
            } else {
                0.0
            };
            if v > best_v + 0.5 {
                continue;
            }
            let h = if x < x0 {
                x0 - x
            } else if x > x1 {
                x - x1
            } else {
                0.0
            };
            let score = h + v * 0.25;
            if best.is_none_or(|(other, _)| score < other) {
                best = Some((score, (first + offset) as u32));
            }
        }
        best.map(|(_, index)| index)
    }

    fn hit_test_linear(&self, x: f32, y: f32) -> Option<u32> {
        let mut best_v = f32::INFINITY;
        for cell in &self.cells {
            if cell.ch == '\n' {
                continue;
            }
            let [_, y0, _, y1] = cell.rect;
            let v = if y < y0 {
                y0 - y
            } else if y > y1 {
                y - y1
            } else {
                0.0
            };
            best_v = best_v.min(v);
        }
        if !best_v.is_finite() {
            return None;
        }
        let mut best: Option<(f32, u32)> = None;
        for (index, cell) in self.cells.iter().enumerate() {
            if cell.ch == '\n' {
                continue;
            }
            let [x0, y0, x1, y1] = cell.rect;
            let v = if y < y0 {
                y0 - y
            } else if y > y1 {
                y - y1
            } else {
                0.0
            };
            if v > best_v + 0.5 {
                continue;
            }
            let h = if x < x0 {
                x0 - x
            } else if x > x1 {
                x - x1
            } else {
                0.0
            };
            let score = h + v * 0.25;
            if best.is_none_or(|(other, _)| score < other) {
                best = Some((score, index as u32));
            }
        }
        best.map(|(_, index)| index)
    }

    /// Inclusive cell range of the word around `index` (alphanumerics plus
    /// apostrophes and underscores).
    pub fn word_at(&self, index: u32) -> (u32, u32) {
        let len = self.cells.len();
        if len == 0 {
            return (0, 0);
        }
        let i = (index as usize).min(len - 1);
        let is_word = |cell: &TextCell| is_word_char(cell.ch);
        if !is_word(&self.cells[i]) {
            return (i as u32, i as u32);
        }
        let line = self.cells[i].line;
        let mut a = i;
        while a > 0 && self.cells[a - 1].line == line && is_word(&self.cells[a - 1]) {
            a -= 1;
        }
        let mut b = i;
        while b + 1 < len && self.cells[b + 1].line == line && is_word(&self.cells[b + 1]) {
            b += 1;
        }
        (a as u32, b as u32)
    }

    /// Inclusive cell range of the line containing `index`, excluding the
    /// line-break cell.
    pub fn line_at(&self, index: u32) -> (u32, u32) {
        let len = self.cells.len();
        if len == 0 {
            return (0, 0);
        }
        let i = (index as usize).min(len - 1);
        let line = self.cells[i].line;
        let mut a = i;
        while a > 0 && self.cells[a - 1].line == line {
            a -= 1;
        }
        let mut b = i;
        while b + 1 < len && self.cells[b + 1].line == line {
            b += 1;
        }
        // Line-break cells carry the id of the line they terminate.
        while b > a && (self.cells[b].ch == '\n' || self.cells[b].line != line) {
            b -= 1;
        }
        if self.cells[b].ch == '\n' && b > a {
            b -= 1;
        }
        (a as u32, b as u32)
    }

    /// Bounding rectangles (page points) covering an inclusive cell range,
    /// one per touched line segment, so adjacent characters merge into a
    /// single highlight box.
    pub fn range_rects(&self, start: u32, end: u32) -> Vec<[f32; 4]> {
        let len = self.cells.len();
        if len == 0 {
            return Vec::new();
        }
        let last = len - 1;
        let a = start.min(end) as usize;
        let b = start.max(end) as usize;
        let mut rects: Vec<[f32; 4]> = Vec::new();
        let mut current: Option<(u32, [f32; 4])> = None;
        for cell in &self.cells[a.min(last)..=b.min(last)] {
            if cell.ch == '\n' {
                if let Some((_, rect)) = current.take() {
                    rects.push(rect);
                }
                continue;
            }
            let [x0, y0, x1, y1] = cell.rect;
            if x1 <= x0 || x1.is_nan() {
                continue;
            }
            match &mut current {
                Some((line, rect)) if *line == cell.line => {
                    rect[0] = rect[0].min(x0);
                    rect[1] = rect[1].min(y0);
                    rect[2] = rect[2].max(x1);
                    rect[3] = rect[3].max(y1);
                }
                _ => {
                    if let Some((_, rect)) = current.take() {
                        rects.push(rect);
                    }
                    current = Some((cell.line, [x0, y0, x1, y1]));
                }
            }
        }
        if let Some((_, rect)) = current {
            rects.push(rect);
        }
        rects
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '\'' || ch == '\u{2019}' || ch == '_'
}

/// Strip diacritics and expand ligatures, preserving case when asked.
fn fold_push(out: &mut Vec<char>, ch: char, case_sensitive: bool) {
    let push_lower = |out: &mut Vec<char>, c: char| {
        if case_sensitive {
            out.push(c);
        } else {
            for lower in c.to_lowercase() {
                out.push(lower);
            }
        }
    };
    // Ligatures expand to their letter sequences.
    match ch {
        'ﬀ' => {
            push_lower(out, 'f');
            push_lower(out, 'f');
            return;
        }
        'ﬁ' => {
            push_lower(out, 'f');
            push_lower(out, 'i');
            return;
        }
        'ﬂ' => {
            push_lower(out, 'f');
            push_lower(out, 'l');
            return;
        }
        'ﬃ' => {
            push_lower(out, 'f');
            push_lower(out, 'f');
            push_lower(out, 'i');
            return;
        }
        'ﬄ' => {
            push_lower(out, 'f');
            push_lower(out, 'f');
            push_lower(out, 'l');
            return;
        }
        'ﬅ' | 'ﬆ' => {
            push_lower(out, 's');
            push_lower(out, 't');
            return;
        }
        'ß' => {
            push_lower(out, 's');
            push_lower(out, 's');
            return;
        }
        _ => {}
    }
    if let Some(base) = strip_diacritic(ch) {
        push_lower(out, base);
        return;
    }
    push_lower(out, ch);
}

/// Map common accented Latin letters to their base letters, preserving case.
fn strip_diacritic(ch: char) -> Option<char> {
    let base = match ch {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' | 'Ǎ' | 'Ȁ' | 'Ȃ' | 'Ạ' | 'Ả' | 'Ấ'
        | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ' | 'Ặ' => 'A',
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ȁ' | 'ȃ' | 'ạ' | 'ả' | 'ấ'
        | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => 'a',
        'Æ' => return None,
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => 'C',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'Ð' | 'Ď' | 'Đ' => 'D',
        'ð' | 'ď' | 'đ' => 'd',
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' | 'Ȅ' | 'Ȇ' | 'Ẹ' | 'Ẻ' | 'Ẽ' | 'Ế'
        | 'Ề' | 'Ể' | 'Ễ' | 'Ệ' => 'E',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ȅ' | 'ȇ' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế'
        | 'ề' | 'ể' | 'ễ' | 'ệ' => 'e',
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => 'G',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'Ĥ' | 'Ħ' => 'H',
        'ĥ' | 'ħ' => 'h',
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' | 'Ǐ' | 'Ȉ' | 'Ȋ' | 'Ỉ' | 'Ị' => {
            'I'
        }
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ȉ' | 'ȋ' | 'ỉ' | 'ị' => {
            'i'
        }
        'Ĵ' => 'J',
        'ĵ' => 'j',
        'Ķ' => 'K',
        'ķ' => 'k',
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' => 'L',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => 'N',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' | 'Ǒ' | 'Ȍ' | 'Ȏ' | 'Ọ' | 'Ỏ' | 'Ố'
        | 'Ồ' | 'Ổ' | 'Ỗ' | 'Ộ' | 'Ớ' | 'Ờ' | 'Ở' | 'Ỡ' | 'Ợ' => 'O',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ǒ' | 'ȍ' | 'ȏ' | 'ọ' | 'ỏ' | 'ố'
        | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => 'o',
        'Ŕ' | 'Ŗ' | 'Ř' => 'R',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'Ś' | 'Ŝ' | 'Ş' | 'Š' => 'S',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'Ţ' | 'Ť' | 'Ŧ' => 'T',
        'ţ' | 'ť' | 'ŧ' => 't',
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'Ǔ' | 'Ȕ' | 'Ȗ' | 'Ụ' | 'Ủ'
        | 'Ứ' | 'Ừ' | 'Ử' | 'Ữ' | 'Ự' => 'U',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ǔ' | 'ȕ' | 'ȗ' | 'ụ' | 'ủ'
        | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => 'u',
        'Ŵ' => 'W',
        'ŵ' => 'w',
        'Ý' | 'Ŷ' | 'Ÿ' => 'Y',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'Ź' | 'Ż' | 'Ž' => 'Z',
        'ź' | 'ż' | 'ž' => 'z',
        _ => return None,
    };
    Some(base)
}

pub(crate) fn normalize_query(query: &str, case_sensitive: bool) -> Vec<char> {
    let mut out = Vec::new();
    let mut pending_space = false;
    for ch in query.chars() {
        if ch == '\u{00AD}' {
            continue;
        }
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        fold_push(&mut out, ch, case_sensitive);
    }
    out
}

// ------------------------------------------------------------------ extraction

struct RawCell {
    ch: char,
    rect: [f64; 4],
    baseline: f64,
    origin_x: f64,
    em: f64,
    order: u64,
}

#[derive(PartialEq)]
struct RunSig {
    first: [f64; 4],
    last: [f64; 4],
    len: usize,
    code: u32,
}

struct TextDevice {
    raw: Vec<RawCell>,
    order: u64,
    last_run: Option<RunSig>,
}

impl Device<'_> for TextDevice {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}

    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        let glyphs = run.glyphs();
        let Some(first) = glyphs.first() else {
            return;
        };
        let first_t = props.transform * first.transform();
        let last_t = props.transform * glyphs[glyphs.len() - 1].transform();
        let sig = RunSig {
            first: sig_of(&first_t),
            last: sig_of(&last_t),
            len: glyphs.len(),
            code: first.char_code(),
        };
        // Fill-and-stroke text is reported twice with identical geometry;
        // keep only the first pass.
        if self.last_run.as_ref() == Some(&sig) {
            return;
        }
        self.last_run = Some(sig);

        let mut chars = Vec::new();
        for (i, glyph) in glyphs.iter().enumerate() {
            let t = props.transform * glyph.transform();
            let [ta, tb, tc, td, te, tf] = t.as_coeffs();
            if !te.is_finite() || !tf.is_finite() {
                continue;
            }
            let mut em = 1000.0 * (tc * tc + td * td).sqrt();
            if em <= 0.05 || !em.is_finite() {
                em = 1000.0 * (ta * ta + tb * tb).sqrt();
            }
            if !em.is_finite() || em <= 0.05 {
                continue;
            }

            let mut advance = match &**glyph {
                Glyph::Outline(outline) => outline.advance_width().map(f64::from).unwrap_or(0.0),
                Glyph::Type3(type3) => type3.advance_width().map(f64::from).unwrap_or(0.0),
            };
            if !advance.is_finite() || advance <= 0.0 {
                // Fall back to the distance to the next glyph's origin,
                // projected onto this glyph's baseline axis.
                let fallback = glyphs
                    .get(i + 1)
                    .and_then(|next| {
                        let nt = props.transform * next.transform();
                        let [_, _, _, _, ne, nf] = nt.as_coeffs();
                        let (dx, dy) = (ne - te, nf - tf);
                        let axis2 = ta * ta + tb * tb;
                        if axis2 <= 1e-12 {
                            return None;
                        }
                        let units = (dx * ta + dy * tb) / axis2;
                        (units > 0.0 && units < 8000.0).then_some(units)
                    })
                    .unwrap_or(500.0);
                advance = fallback;
            }

            chars.clear();
            glyph_chars_into(glyph, &mut chars);
            if chars.is_empty() {
                continue;
            }
            let count = chars.len() as f64;
            let baseline = tf;
            let origin_x = te;
            for (j, &ch) in chars.iter().enumerate() {
                let x0 = advance * j as f64 / count;
                let x1 = advance * (j + 1) as f64 / count;
                let rect = glyph_rect(&t, x0, x1);
                let order = self.order;
                self.order += 1;
                self.raw.push(RawCell {
                    ch,
                    rect,
                    baseline,
                    origin_x,
                    em,
                    order,
                });
            }
        }
    }

    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<hayro::hayro_interpret::SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}
}

fn sig_of(t: &Affine) -> [f64; 4] {
    let [a, b, _, _, e, f] = t.as_coeffs();
    [a, b, e, f]
}

/// Axis-aligned device-space box for the glyph slice `x0..x1` (glyph units,
/// 1000 per em), spanning a generous ascender/descender band.
fn glyph_rect(t: &Affine, x0: f64, x1: f64) -> [f64; 4] {
    const DESCENT: f64 = -220.0;
    const ASCENT: f64 = 820.0;
    let [a, b, c, d, e, f] = t.as_coeffs();
    let p0 = a * x0 + c * DESCENT + e;
    let p0y = b * x0 + d * DESCENT + f;
    let p1 = a * x1 + c * DESCENT + e;
    let p1y = b * x1 + d * DESCENT + f;
    let p2 = a * x0 + c * ASCENT + e;
    let p2y = b * x0 + d * ASCENT + f;
    let p3 = a * x1 + c * ASCENT + e;
    let p3y = b * x1 + d * ASCENT + f;
    [
        p0.min(p1).min(p2).min(p3),
        p0y.min(p1y).min(p2y).min(p3y),
        p0.max(p1).max(p2).max(p3),
        p0y.max(p1y).max(p2y).max(p3y),
    ]
}

fn glyph_chars_into(glyph: &Glyph<'_>, out: &mut Vec<char>) {
    match glyph.as_unicode() {
        Some(BfString::Char(ch)) => push_printable(out, ch),
        Some(BfString::String(text)) => {
            for ch in text.chars() {
                push_printable(out, ch);
            }
        }
        None => {
            if let Some(ch) = fallback_char(glyph.char_code()) {
                push_printable(out, ch);
            }
        }
    }
}

fn push_printable(out: &mut Vec<char>, ch: char) {
    if ch == '\t' {
        out.push(' ');
    } else if !ch.is_control() {
        out.push(ch);
    }
}

/// When a font has no Unicode map, raw character codes are still usable for
/// ASCII and Latin-1, which covers most simple fonts.
fn fallback_char(code: u32) -> Option<char> {
    if code == 0xa0 {
        return Some(' ');
    }
    if (0x20..=0x7e).contains(&code) || (0xa1..=0xff).contains(&code) {
        char::from_u32(code)
    } else {
        None
    }
}

/// Extract the positioned text of one page. The returned geometry is in page
/// points with the same top-left, y-down orientation used by rendering.
pub fn extract_page(page: &Page<'_>) -> PageText {
    let (width, height) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, width as f64, height as f64),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut device = TextDevice {
        raw: Vec::new(),
        order: 0,
        last_run: None,
    };
    interpret_page(page, &mut context, &mut device);
    build_page_text(device.raw)
}

fn build_page_text(mut raw: Vec<RawCell>) -> PageText {
    raw.retain(|cell| {
        cell.rect.iter().all(|v| v.is_finite())
            && cell.rect[2] > cell.rect[0]
            && cell.rect[3] > cell.rect[1]
            && cell.em > 0.05
    });
    raw.sort_by(|a, b| {
        a.baseline
            .partial_cmp(&b.baseline)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(
                a.origin_x
                    .partial_cmp(&b.origin_x)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
            .then(a.order.cmp(&b.order))
    });

    // Cluster baselines into lines, top to bottom.
    let mut grouped: Vec<Vec<RawCell>> = Vec::new();
    let mut line_baseline: Vec<f64> = Vec::new();
    let mut line_em: Vec<f64> = Vec::new();
    for cell in raw {
        let joins = grouped.last().is_some_and(|_| {
            let base = *line_baseline.last().unwrap();
            let em = *line_em.last().unwrap();
            let tolerance = 0.42 * (em + cell.em) * 0.5;
            let ratio = cell.em / em;
            (cell.baseline - base).abs() <= tolerance && (0.4..=2.5).contains(&ratio)
        });
        if joins {
            let em = line_em.last_mut().unwrap();
            *em = em.max(cell.em);
            grouped.last_mut().unwrap().push(cell);
        } else {
            line_baseline.push(cell.baseline);
            line_em.push(cell.em);
            grouped.push(vec![cell]);
        }
    }

    let mut cells: Vec<TextCell> = Vec::new();
    let line_count = grouped.len();
    for (line_index, mut line) in grouped.into_iter().enumerate() {
        line.sort_by(|a, b| {
            a.origin_x
                .partial_cmp(&b.origin_x)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(
                    a.rect[0]
                        .partial_cmp(&b.rect[0])
                        .unwrap_or(std::cmp::Ordering::Equal),
                )
                .then(a.order.cmp(&b.order))
        });
        let line_id = line_index as u32;

        let mut previous: Option<&RawCell> = None;
        for cell in &line {
            if let Some(prev) = previous {
                let gap = cell.rect[0] - prev.rect[2];
                let em = (prev.em + cell.em) * 0.5;
                if gap > 0.22 * em
                    && !prev.ch.is_whitespace()
                    && !cell.ch.is_whitespace()
                    && prev.rect[2] < cell.rect[0]
                {
                    cells.push(TextCell {
                        ch: ' ',
                        rect: [
                            prev.rect[2] as f32,
                            prev.rect[1].min(cell.rect[1]) as f32,
                            cell.rect[0] as f32,
                            prev.rect[3].max(cell.rect[3]) as f32,
                        ],
                        line: line_id,
                    });
                }
            }
            cells.push(TextCell {
                ch: cell.ch,
                rect: [
                    cell.rect[0] as f32,
                    cell.rect[1] as f32,
                    cell.rect[2] as f32,
                    cell.rect[3] as f32,
                ],
                line: line_id,
            });
            previous = Some(cell);
        }
        if line_index + 1 < line_count {
            let end_x = cells.last().map(|cell| cell.rect[2]).unwrap_or_default();
            let y = cells.last().map(|cell| cell.rect[3]).unwrap_or_default();
            cells.push(TextCell {
                ch: '\n',
                rect: [end_x, y, end_x, y],
                line: line_id,
            });
        }
    }

    // Line bands for binary-search hit testing. Cells for one line are
    // contiguous in reading order.
    let mut lines: Vec<TextLine> = Vec::new();
    let mut current_line: Option<u32> = None;
    for (index, cell) in cells.iter().enumerate() {
        if cell.ch == '\n' {
            continue;
        }
        let index_u = index as u32;
        if current_line == Some(cell.line)
            && let Some(line) = lines.last_mut()
        {
            line.y0 = line.y0.min(cell.rect[1]);
            line.y1 = line.y1.max(cell.rect[3]);
            line.last = index_u;
        } else {
            lines.push(TextLine {
                y0: cell.rect[1],
                y1: cell.rect[3],
                first: index_u,
                last: index_u,
            });
            current_line = Some(cell.line);
        }
    }

    PageText {
        cells,
        lines,
        hay: OnceLock::new(),
        hay_case: OnceLock::new(),
    }
}

/// Build the folded search index for a page. `case_sensitive` preserves case
/// while still folding ligatures, diacritics, hyphenated breaks and whitespace.
fn build_search_index(cells: &[TextCell], case_sensitive: bool) -> (Vec<char>, Vec<u32>) {
    let mut hay = Vec::with_capacity(cells.len());
    let mut map = Vec::with_capacity(cells.len());
    let mut pending_space: Option<u32> = None;
    let mut suppress_space = false;
    let mut folded = Vec::new();
    let mut index = 0usize;
    while index < cells.len() {
        let ch = cells[index].ch;
        if ch == '\u{00AD}' {
            index += 1;
            continue;
        }
        let is_hyphen = matches!(ch, '-' | '\u{2010}' | '\u{2011}');
        if is_hyphen && hyphen_ends_line(cells, index) {
            suppress_space = true;
            index += 1;
            continue;
        }
        if ch == '\n' || ch.is_whitespace() {
            if !hay.is_empty() && pending_space.is_none() {
                pending_space = Some(index as u32);
            }
            index += 1;
            continue;
        }
        if let Some(ws) = pending_space.take() {
            if suppress_space {
                suppress_space = false;
            } else {
                hay.push(' ');
                map.push(ws);
            }
        }
        let index_u = index as u32;
        folded.clear();
        fold_push(&mut folded, ch, case_sensitive);
        for &c in &folded {
            hay.push(c);
            map.push(index_u);
        }
        index += 1;
    }
    (hay, map)
}

/// True when the hyphen at `index` is the last glyph on its line, i.e. only
/// whitespace or a line-break cell follows it before the line ends.
fn hyphen_ends_line(cells: &[TextCell], index: usize) -> bool {
    let line = cells[index].line;
    for cell in &cells[index + 1..] {
        if cell.ch == '\n' {
            return true;
        }
        if cell.line != line {
            return true;
        }
        if !cell.ch.is_whitespace() {
            return false;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Smoke test against the bundled sample PDF: text comes out in reading
    /// order, the known heading is extracted, and cell rectangles land inside
    /// the page.
    #[test]
    fn extracts_text_from_a_real_pdf() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sample.pdf");
        let bytes = std::fs::read(&path).expect("bundled sample.pdf should exist");
        let pdf = hayro::hayro_syntax::Pdf::new(bytes).unwrap();
        let pages = pdf.pages();
        assert_eq!(pages.len(), 5);
        let mut found_heading = false;
        for (index, page) in pages.iter().enumerate() {
            let text = extract_page(page);
            let (w, h) = page.render_dimensions();
            let plain: String = text.cells.iter().map(|c| c.ch).collect();
            if plain.contains("Sample Document") {
                found_heading = true;
            }
            for cell in &text.cells {
                if cell.ch != '\n' && cell.ch != ' ' {
                    assert!(
                        cell.rect[0] >= -1.0 && cell.rect[2] <= w + 1.0,
                        "cell x out of page: {:?} on page {} (w={})",
                        cell.rect,
                        index + 1,
                        w
                    );
                    assert!(
                        cell.rect[1] >= -1.0 && cell.rect[3] <= h + 1.0,
                        "cell y out of page: {:?} on page {} (h={})",
                        cell.rect,
                        index + 1,
                        h
                    );
                }
            }
        }
        assert!(
            found_heading,
            "expected the sample heading in extracted text"
        );
    }

    #[test]
    fn search_collapses_whitespace_and_ignores_case() {
        // Two lines: "Hello world" / "again".
        let rect = |i: usize| [i as f32 * 10.0, 0.0, i as f32 * 10.0 + 8.0, 10.0];
        let mut cells = Vec::new();
        for (i, ch) in "Hello world".chars().enumerate() {
            cells.push(TextCell {
                ch,
                rect: rect(i),
                line: 0,
            });
        }
        cells.push(TextCell {
            ch: '\n',
            rect: [110.0, 10.0, 110.0, 10.0],
            line: 0,
        });
        for (i, ch) in "again".chars().enumerate() {
            cells.push(TextCell {
                ch,
                rect: rect(i),
                line: 1,
            });
        }
        let hay: Vec<char> = "hello world again".chars().collect();
        let mut map: Vec<u32> = (0..=10).collect();
        map.push(11); // the line-break cell doubles as the collapsed space
        map.extend(12..=16);
        let page = PageText {
            cells,
            lines: Vec::new(),
            hay: OnceLock::from((hay.clone(), map)),
            hay_case: OnceLock::new(),
        };
        // "world again" spans the line break.
        let hits = page.find("WORLD   again");
        assert_eq!(hits, vec![(6, 16)]);
        assert_eq!(page.text_range(6, 16), "world\nagain");
        assert_eq!(page.text_range(0, 16), "Hello world\nagain");
        assert_eq!(page.find("missing"), Vec::new());
    }

    #[test]
    fn word_and_line_selection() {
        let mut cells = Vec::new();
        let push = |cells: &mut Vec<TextCell>, s: &str, line: u32, start: usize| {
            for (i, ch) in s.chars().enumerate() {
                let x = (start + i) as f32 * 10.0;
                cells.push(TextCell {
                    ch,
                    rect: [x, line as f32 * 20.0, x + 8.0, line as f32 * 20.0 + 10.0],
                    line,
                });
            }
        };
        push(&mut cells, "cat dog", 0, 0);
        let n = cells.len() as u32;
        cells.push(TextCell {
            ch: '\n',
            rect: [70.0, 10.0, 70.0, 10.0],
            line: 0,
        });
        push(&mut cells, "bird", 1, 0);
        let page = PageText {
            cells,
            lines: Vec::new(),
            hay: OnceLock::new(),
            hay_case: OnceLock::new(),
        };
        assert_eq!(page.word_at(5), (4, 6));
        assert_eq!(page.line_at(5), (0, 6));
        assert_eq!(page.line_at(n + 1), (n + 1, n + 4));
        assert_eq!(page.text_range(4, 6), "dog");
        assert_eq!(page.text_range(0, n + 4), "cat dog\nbird");
        let rects = page.range_rects(4, 6);
        assert_eq!(rects.len(), 1);
        assert!((rects[0][0] - 40.0).abs() < 1e-4);
        assert!((rects[0][2] - 68.0).abs() < 1e-4);
    }
}
