//! PDF access: page geometry, tiled raw-pixel rasterization, reading-mode
//! derivatives, and the small worker pool that renders tiles off the UI thread.
//!
//! Rendering goes straight from hayro's `vello_cpu` pixmap into GPUI's
//! `RenderImage` BGRA buffer - there is no PNG encode/decode round trip.

use std::cmp::Ordering as CmpOrdering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use anyhow::{Context as _, Result, anyhow};
use async_channel::{Receiver, Sender};
use gpui::{RenderImage, SharedString};
use hayro::hayro_interpret::{InterpreterSettings, TransformExt};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, Rect as PdfRect, String as PdfString,
};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};
use serde::{Deserialize, Serialize};

/// Edge length of one raster tile, in pixels. A tile is small enough that
/// workers finish quickly and queued work can be dropped when the viewport
/// moves on.
pub const TILE_SIZE: u32 = 768;

/// Quantize an output raster scale (device pixels per PDF point) into
/// millionths so a tile cache key names the exact scale it was rasterized at.
/// Keeping the exact effective scale (`layout.scale * dpr`) lets each tile
/// texture map 1:1 onto device pixels instead of being bilinearly resampled
/// across a mismatched raster scale.
pub fn out_scale_micros(scale: f32) -> u32 {
    (scale.max(0.0) * 1_000_000.0)
        .round()
        .clamp(0.0, u32::MAX as f32) as u32
}

pub fn out_scale_from_micros(micros: u32) -> f32 {
    micros as f32 / 1_000_000.0
}

pub fn dpr_milli(dpr: f32) -> u16 {
    (dpr.max(0.1) * 1000.0)
        .round()
        .clamp(100.0, f32::from(u16::MAX)) as u16
}

/// How a page is toned for reading. Light renders are cached once; the other
/// modes are derived from the cached pixels without rasterizing the page again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadingMode {
    #[default]
    Normal,
    /// Slightly dimmed paper (multiply by 0.85).
    Dim,
    /// Hue-preserving lightness inversion with a mild warm paper tint.
    Dark,
    /// Warm cream paper with dark sepia ink.
    Sepia,
}

impl ReadingMode {
    pub const ALL: [ReadingMode; 4] = [Self::Normal, Self::Dim, Self::Dark, Self::Sepia];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Dim => "Dim",
            Self::Dark => "Dark",
            Self::Sepia => "Sepia",
        }
    }
}

/// One raster tile or thumbnail in light form: premultiplied RGBA, opaque.
#[derive(Clone)]
pub struct TileBase {
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
}

impl TileBase {
    // Reuse the raster allocation for both display and later tone changes.
    fn into_normal(mut self) -> Arc<RenderImage> {
        for pixel in self.rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        image_from_bgra(self.width.into(), self.height.into(), self.rgba)
    }

    #[cfg(test)]
    fn to_image(&self, mode: ReadingMode) -> Arc<RenderImage> {
        tone(&self.clone().into_normal(), mode)
    }
}

fn tone(base: &Arc<RenderImage>, mode: ReadingMode) -> Arc<RenderImage> {
    if mode == ReadingMode::Normal {
        return base.clone();
    }
    let size = base.size(0);
    let bytes = base.as_bytes(0).expect("raster has one frame");
    let src_pixels = bytes.as_chunks::<4>().0;
    let mut out = vec![0u8; bytes.len()];
    let dst_pixels = out.as_chunks_mut::<4>().0;
    match mode {
        ReadingMode::Normal => unreachable!(),
        ReadingMode::Dim => {
            let lut = dim_lut();
            for (src, dst) in src_pixels.iter().zip(dst_pixels) {
                *dst = [
                    lut[usize::from(src[0])],
                    lut[usize::from(src[1])],
                    lut[usize::from(src[2])],
                    src[3],
                ];
            }
        }
        ReadingMode::Dark => {
            let tables = dark_tables();
            for (src, dst) in src_pixels.iter().zip(dst_pixels) {
                let (r, g, b) = dark_pixel_fast(tables, src[2], src[1], src[0]);
                *dst = [b, g, r, src[3]];
            }
        }
        ReadingMode::Sepia => {
            for (src, dst) in src_pixels.iter().zip(dst_pixels) {
                let (r, g, b) = sepia_pixel(src[2], src[1], src[0]);
                *dst = [b, g, r, src[3]];
            }
        }
    }
    image_from_bgra(size.width.0 as u32, size.height.0 as u32, out)
}

fn image_from_bgra(width: u32, height: u32, out: Vec<u8>) -> Arc<RenderImage> {
    let buffer = image::RgbaImage::from_raw(width, height, out)
        .expect("tile buffer always matches its dimensions");
    let frame = image::Frame::new(buffer);
    Arc::new(RenderImage::new(smallvec::smallvec![frame]))
}

/// A highlighter mask cropped to the highlighted area of one tile: the image
/// plus its origin and size in tile raster pixels. Drawn over the tile with
/// straight alpha, it tints only the paper, leaving glyph pixels untouched.
#[derive(Clone)]
pub struct HighlightMask {
    pub image: Arc<RenderImage>,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl HighlightMask {
    pub fn byte_len(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// Build a cropped highlighter mask from a toned tile image. `rects` are
/// inclusive-exclusive tile raster pixel bounds. Pixels that are page paper
/// get the highlighter colour; ink pixels get zero alpha (with a soft curve
/// over anti-aliased glyph edges), so text is never washed out by the wash.
pub fn build_highlight_mask(
    source: &RenderImage,
    mode: ReadingMode,
    rects: &[[u32; 4]],
    rgb: [u8; 3],
    alpha: f32,
) -> Option<HighlightMask> {
    let size = source.size(0);
    let sw = u32::try_from(size.width.0).ok().filter(|w| *w > 0)?;
    let sh = u32::try_from(size.height.0).ok().filter(|h| *h > 0)?;
    let bytes = source.as_bytes(0)?;
    if bytes.len() < sw as usize * sh as usize * 4 {
        return None;
    }

    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0;
    let mut max_y = 0;
    for rect in rects {
        let x0 = rect[0].min(sw);
        let x1 = rect[2].min(sw);
        let y0 = rect[1].min(sh);
        let y1 = rect[3].min(sh);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x1);
        max_y = max_y.max(y1);
    }
    if min_x >= max_x || min_y >= max_y {
        return None;
    }
    let bw = max_x - min_x;
    let bh = max_y - min_y;
    let mut out = vec![0u8; bw as usize * bh as usize * 4];
    let alphas = highlight_alpha_lut(mode, alpha);

    for rect in rects {
        let x0 = rect[0].clamp(min_x, max_x);
        let x1 = rect[2].clamp(min_x, max_x);
        let y0 = rect[1].clamp(min_y, max_y);
        let y1 = rect[3].clamp(min_y, max_y);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        for y in y0..y1 {
            let src_row = y as usize * sw as usize * 4;
            let dst_row = (y - min_y) as usize * bw as usize * 4;
            for x in x0..x1 {
                let si = src_row + x as usize * 4;
                // Tile frames are in BGRA order.
                let b = f32::from(bytes[si]);
                let g = f32::from(bytes[si + 1]);
                let r = f32::from(bytes[si + 2]);
                let luma = (0.299 * r + 0.587 * g + 0.114 * b).round() as usize;
                let a = alphas[luma.min(255)];
                if a > 0 {
                    let di = dst_row + (x - min_x) as usize * 4;
                    out[di] = rgb[2];
                    out[di + 1] = rgb[1];
                    out[di + 2] = rgb[0];
                    out[di + 3] = a;
                }
            }
        }
    }

    let buffer = image::RgbaImage::from_raw(bw, bh, out)?;
    let frame = image::Frame::new(buffer);
    Some(HighlightMask {
        image: Arc::new(RenderImage::new(smallvec::smallvec![frame])),
        x: min_x,
        y: min_y,
        width: bw,
        height: bh,
    })
}

/// Per-luma alpha lookup so mask building stays a single table index per
/// pixel. Paper maps to the full wash; ink (and anti-aliased glyph edges)
/// maps toward zero alpha.
fn highlight_alpha_lut(mode: ReadingMode, alpha: f32) -> [u8; 256] {
    let luma = |(r, g, b): (u8, u8, u8)| {
        0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)
    };
    let paper_luma = luma(apply_mode(mode, 255, 255, 255));
    let ink_luma = luma(apply_mode(mode, 0, 0, 0));
    let dark_page = ink_luma > paper_luma;
    let span = (ink_luma - paper_luma).abs().max(1.0);
    let alpha = alpha.clamp(0.0, 1.0);
    std::array::from_fn(|v| {
        let l = v as f32;
        let bg = if dark_page {
            (ink_luma - l) / span
        } else {
            (l - ink_luma) / span
        }
        .clamp(0.0, 1.0)
        .powf(1.35);
        (alpha * bg * 255.0).round().clamp(0.0, 255.0) as u8
    })
}

/// A tile's identity in the cache: document is implicit (one cache per tab),
/// but the exact raster scale (CSS zoom times DPR) and tile grid position are
/// part of the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    pub page: u32,
    pub out_scale_micros: u32,
    pub tile: (u16, u16),
}

impl TileKey {
    pub fn out_scale(self) -> f32 {
        out_scale_from_micros(self.out_scale_micros)
    }
}

/// Thumbnail identity: page and target pixel width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ThumbKey {
    pub page: u32,
    pub width_px: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderKind {
    Tile(TileKey),
    Thumb(ThumbKey),
}

#[derive(Clone)]
pub struct RenderRequest {
    pub tab_id: u64,
    pub kind: RenderKind,
    pub doc: Arc<Document>,
    /// Light pixels, when a cached base can be toned instead of re-rasterized.
    pub base: Option<Arc<RenderImage>>,
    pub mode: ReadingMode,
}

pub struct RenderResult {
    pub tab_id: u64,
    pub kind: RenderKind,
    pub mode: ReadingMode,
    /// Present when a toned image also produced a new light tile.
    pub base: Option<Arc<RenderImage>>,
    pub image: Option<Arc<RenderImage>>,
    pub error: Option<String>,
}

/// Where a link or outline entry points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// A page in this document, zero-based.
    Page(usize),
    /// An external URI, shown for confirmation before opening.
    Uri(String),
    /// A link kind this minimal reader understands the rectangle of but not
    /// the destination of (launch actions, remote files, ...).
    Unsupported,
}

/// A clickable link annotation, in display points (top-left, y-down).
#[derive(Clone, Debug)]
pub struct Link {
    pub rect: [f32; 4],
    pub target: LinkTarget,
}

/// One flattened outline entry. `depth` controls indentation in the sidebar.
#[derive(Clone, Debug)]
pub struct OutlineEntry {
    pub title: SharedString,
    pub depth: u16,
    pub page: Option<usize>,
}

// ------------------------------------------------------------------ worker pool

struct QueuedJob {
    priority: u8,
    seq: u64,
    request: RenderRequest,
    generation: u64,
}

impl PartialEq for QueuedJob {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}
impl Eq for QueuedJob {}
impl PartialOrd for QueuedJob {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrdering> {
        Some(self.cmp(other))
    }
}
impl Ord for QueuedJob {
    // Reversed so the max-heap pops the lowest priority number (most urgent)
    // and then the oldest job first.
    fn cmp(&self, other: &Self) -> CmpOrdering {
        other
            .priority
            .cmp(&self.priority)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

struct PoolState {
    queue: BinaryHeap<QueuedJob>,
    wanted: HashSet<(RenderKind, ReadingMode)>,
    generation: u64,
    next_seq: u64,
    running: usize,
    closed: bool,
}

struct PoolShared {
    state: Mutex<PoolState>,
    cond: Condvar,
    results: Sender<RenderResult>,
}

impl PoolShared {
    fn finish(&self, result: RenderResult) {
        {
            let mut state = self.state.lock().unwrap();
            state.running = state.running.saturating_sub(1);
        }
        let _ = self.results.try_send(result);
    }
}

/// Shared pool of worker threads with a priority queue: visible tiles first,
/// then margin tiles, then thumbnails. Stale generations and views that are no
/// longer wanted are dropped before rendering starts.
pub struct TilePool {
    shared: Arc<PoolShared>,
    results: Receiver<RenderResult>,
}

impl TilePool {
    pub fn new(workers: u8) -> Self {
        let (tx, rx) = async_channel::unbounded();
        let shared = Arc::new(PoolShared {
            state: Mutex::new(PoolState {
                queue: BinaryHeap::new(),
                wanted: HashSet::new(),
                generation: 0,
                next_seq: 0,
                running: 0,
                closed: false,
            }),
            cond: Condvar::new(),
            results: tx,
        });
        let count = workers.max(1);
        for index in 0..count {
            let shared = shared.clone();
            let _ = std::thread::Builder::new()
                .name(format!("rpdf-tile-{index}"))
                .spawn(move || worker_loop(shared));
        }
        Self {
            shared,
            results: rx,
        }
    }

    /// Async receiver drained by the reader's pump task, one per reader.
    pub fn results(&self) -> Receiver<RenderResult> {
        self.results.clone()
    }

    /// Start a new view generation. Queued jobs from older generations are
    /// dropped; already-running jobs finish and still deliver a result, which
    /// is harmless because their tile keys stay valid. Returns the generation
    /// and the identities of jobs that were dropped from the queue.
    #[allow(clippy::type_complexity)]
    pub fn new_generation(&mut self) -> (u64, Vec<(RenderKind, ReadingMode)>) {
        let mut state = self.shared.state.lock().unwrap();
        state.generation = state.generation.wrapping_add(1);
        let dropped = state
            .queue
            .drain()
            .map(|job| (job.request.kind, job.request.mode))
            .collect();
        state.wanted.clear();
        let generation = state.generation;
        drop(state);
        self.shared.cond.notify_all();
        (generation, dropped)
    }

    /// Replace the set of jobs the current viewport wants. Queued jobs that
    /// are no longer wanted are removed; returns their identities so the
    /// caller can clear its in-flight bookkeeping.
    pub fn set_wanted(
        &mut self,
        wanted: &HashSet<(RenderKind, ReadingMode)>,
    ) -> Vec<(RenderKind, ReadingMode)> {
        let mut state = self.shared.state.lock().unwrap();
        if state.wanted == *wanted {
            return Vec::new();
        }
        let generation = state.generation;
        let mut dropped = Vec::new();
        state.queue.retain(|job| {
            let keep = job.generation == generation
                && wanted.contains(&(job.request.kind, job.request.mode));
            if !keep {
                dropped.push((job.request.kind, job.request.mode));
            }
            keep
        });
        state.wanted = wanted.clone();
        dropped
    }

    /// Queue a job if it is still wanted in the current generation. Returns
    /// false when the request was rejected (stale or no longer wanted).
    pub fn enqueue(&mut self, priority: u8, request: RenderRequest, generation: u64) -> bool {
        let mut state = self.shared.state.lock().unwrap();
        let key = (request.kind, request.mode);
        if state.closed || generation != state.generation || !state.wanted.contains(&key) {
            return false;
        }
        let seq = state.next_seq;
        state.next_seq = state.next_seq.wrapping_add(1);
        state.queue.push(QueuedJob {
            priority,
            seq,
            request,
            generation,
        });
        drop(state);
        self.shared.cond.notify_one();
        true
    }

    #[cfg(test)]
    pub fn try_recv(&self) -> Option<RenderResult> {
        self.results.try_recv().ok()
    }
}

impl Drop for TilePool {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap();
        state.closed = true;
        state.queue.clear();
        drop(state);
        self.shared.cond.notify_all();
    }
}

fn worker_loop(shared: Arc<PoolShared>) {
    // vello_cpu recommends one persistent `Resources` per renderer: it keeps
    // the glyph preparation cache and atlas warm across tiles.
    let mut resources = Resources::default();
    loop {
        let job = {
            let mut state = shared.state.lock().unwrap();
            loop {
                if state.closed {
                    return;
                }
                if let Some(job) = state.queue.pop() {
                    if job.generation != state.generation
                        || !state.wanted.contains(&(job.request.kind, job.request.mode))
                    {
                        continue;
                    }
                    state.running += 1;
                    break job;
                }
                state = shared.cond.wait(state).unwrap();
            }
        };

        let tab_id = job.request.tab_id;
        let result = match execute(job.request, &mut resources) {
            Ok((kind, mode, base, image)) => RenderResult {
                tab_id,
                kind,
                mode,
                base,
                image: Some(image),
                error: None,
            },
            Err((kind, mode, error)) => RenderResult {
                tab_id,
                kind,
                mode,
                base: None,
                image: None,
                error: Some(error),
            },
        };
        shared.finish(result);
    }
}

type JobOutput = (
    RenderKind,
    ReadingMode,
    Option<Arc<RenderImage>>,
    Arc<RenderImage>,
);
type JobError = (RenderKind, ReadingMode, String);

fn execute(
    request: RenderRequest,
    resources: &mut Resources,
) -> std::result::Result<JobOutput, JobError> {
    let RenderRequest {
        kind,
        doc,
        base,
        mode,
        ..
    } = request;
    let cached_base = base.is_some();
    let base = match base {
        Some(base) => base,
        None => {
            let rendered = match kind {
                RenderKind::Tile(key) => doc
                    .render_tile(key.page as usize, key.out_scale(), key.tile, resources)
                    .map(TileBase::into_normal),
                RenderKind::Thumb(key) => doc
                    .render_thumbnail(key.page as usize, key.width_px, resources)
                    .map(TileBase::into_normal),
            };
            match rendered {
                Ok(base) => base,
                Err(err) => return Err((kind, mode, format!("{err:#}"))),
            }
        }
    };
    let image = tone(&base, mode);
    let new_base = (!cached_base && mode != ReadingMode::Normal).then_some(base);
    Ok((kind, mode, new_base, image))
}

/// Dim-mode lookup table, built from the same float formula the original
/// per-pixel code used so every output byte is identical.
fn dim_lut() -> &'static [u8; 256] {
    static LUT: OnceLock<[u8; 256]> = OnceLock::new();
    LUT.get_or_init(|| std::array::from_fn(|v| (v as f32 * 0.85).round() as u8))
}

/// Precomputed curves for dark mode. `linear` is the sRGB -> linear table for
/// 8-bit inputs; `srgb` is a fine-grained linear -> sRGB table indexed by
/// `v * 65535` so the per-pixel hot loop has no `powf` calls and stays within
/// one output level of the exact curve.
struct DarkTables {
    linear: [f32; 256],
    srgb: Vec<u8>,
}

fn dark_tables() -> &'static DarkTables {
    static TABLES: OnceLock<DarkTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let linear = std::array::from_fn(|v| {
            let s = v as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        });
        let srgb = (0..=65535u32)
            .map(|i| {
                let v = i as f32 / 65535.0;
                let s = if v <= 0.0031308 {
                    v * 12.92
                } else {
                    1.055 * v.powf(1.0 / 2.4) - 0.055
                };
                (s * 255.0).round() as u8
            })
            .collect();
        DarkTables { linear, srgb }
    })
}

/// Convert one opaque pixel. Kept as a free function so the mode behaviour is
/// unit-testable without building images.
fn apply_mode(mode: ReadingMode, r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    match mode {
        ReadingMode::Normal => (r, g, b),
        ReadingMode::Dim => {
            let lut = dim_lut();
            (
                lut[usize::from(r)],
                lut[usize::from(g)],
                lut[usize::from(b)],
            )
        }
        ReadingMode::Dark => dark_pixel_fast(dark_tables(), r, g, b),
        ReadingMode::Sepia => sepia_pixel(r, g, b),
    }
}

/// Weighted luma mapped onto a warm cream->dark-brown ramp.
fn sepia_pixel(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let luma = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
    let out_r = (luma * 0.95 + 15.0).round().clamp(0.0, 255.0) as u8;
    let out_g = (luma * 0.89 + 12.0).round().clamp(0.0, 255.0) as u8;
    let out_b = (luma * 0.78 + 10.0).round().clamp(0.0, 255.0) as u8;
    (out_r, out_g, out_b)
}

/// Hue-preserving dark mode: convert to linear light, compute luma, and shift
/// every channel by the same amount so the new luma is `1 - old_luma`. That
/// keeps red red-ish instead of turning it cyan the way plain RGB inversion
/// does. A small warm lift keeps white paper from becoming pure black.
fn dark_pixel_fast(tables: &DarkTables, r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    const WARM_LIFT: [f32; 3] = [0.012, 0.010, 0.006];
    let lin = [
        tables.linear[usize::from(r)],
        tables.linear[usize::from(g)],
        tables.linear[usize::from(b)],
    ];
    let luma = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
    let shift = 1.0 - 2.0 * luma;
    let to_srgb = |lin: f32, lift: f32| -> u8 {
        let v = (lin + shift + lift).clamp(0.0, 1.0);
        tables.srgb[(v * 65535.0).round() as usize]
    };
    (
        to_srgb(lin[0], WARM_LIFT[0]),
        to_srgb(lin[1], WARM_LIFT[1]),
        to_srgb(lin[2], WARM_LIFT[2]),
    )
}

/// Original per-pixel dark conversion kept for equivalence tests.
#[cfg(test)]
fn dark_pixel_reference(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    fn to_linear(v: u8) -> f32 {
        let s = f32::from(v) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    fn to_srgb(v: f32) -> u8 {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round() as u8
    }

    const WARM_LIFT: [f32; 3] = [0.012, 0.010, 0.006];
    let lin = [to_linear(r), to_linear(g), to_linear(b)];
    let luma = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
    let shift = 1.0 - 2.0 * luma;
    let out = [
        to_srgb(lin[0] + shift + WARM_LIFT[0]),
        to_srgb(lin[1] + shift + WARM_LIFT[1]),
        to_srgb(lin[2] + shift + WARM_LIFT[2]),
    ];
    (out[0], out[1], out[2])
}

// ------------------------------------------------------- annotations & outline

/// Resolve an array element that may be an indirect reference.
fn resolve_object<'a>(pdf: &'a Pdf, item: MaybeRef<Object<'a>>) -> Option<Object<'a>> {
    match item {
        MaybeRef::NotRef(obj) => Some(obj),
        MaybeRef::Ref(r) => pdf.xref().get::<Object<'a>>(r.into()),
    }
}

fn decode_pdf_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        let ch = match byte {
            0x80 => '\u{20AC}',
            0x82 => '\u{201A}',
            0x83 => '\u{0192}',
            0x84 => '\u{201E}',
            0x85 => '\u{2026}',
            0x86 => '\u{2020}',
            0x87 => '\u{2021}',
            0x88 => '\u{02C6}',
            0x89 => '\u{2030}',
            0x8A => '\u{0160}',
            0x8B => '\u{2039}',
            0x8C => '\u{0152}',
            0x8E => '\u{017D}',
            0x91 => '\u{2018}',
            0x92 => '\u{2019}',
            0x93 => '\u{201C}',
            0x94 => '\u{201D}',
            0x95 => '\u{2022}',
            0x96 => '\u{2013}',
            0x97 => '\u{2014}',
            0x98 => '\u{02DC}',
            0x99 => '\u{2122}',
            0x9A => '\u{0161}',
            0x9B => '\u{203A}',
            0x9C => '\u{0153}',
            0x9E => '\u{017E}',
            0x9F => '\u{0178}',
            other => char::from(other),
        };
        out.push(ch);
    }
    out
}

fn dest_first_item(item: MaybeRef<Object<'_>>, page_ids: &[ObjectIdentifier]) -> Option<usize> {
    match item {
        MaybeRef::Ref(r) => page_ids.iter().position(|id| *id == r.into()),
        MaybeRef::NotRef(Object::Number(number)) => {
            let index = number.as_i64();
            (index >= 0 && (index as usize) < page_ids.len()).then_some(index as usize)
        }
        MaybeRef::NotRef(Object::Dict(dict)) => dict
            .obj_id()
            .and_then(|id| page_ids.iter().position(|other| *other == id)),
        _ => None,
    }
}

fn dest_page<'a>(
    obj: Object<'a>,
    page_ids: &[ObjectIdentifier],
    named: &HashMap<String, Option<usize>>,
) -> Option<usize> {
    match obj {
        Object::Array(array) => {
            let first = array.raw_iter().next()?;
            dest_first_item(first, page_ids)
        }
        Object::Name(name) => named.get(name.as_str()).copied().flatten(),
        Object::String(string) => named
            .get(&decode_pdf_text(string.as_bytes()))
            .copied()
            .flatten(),
        Object::Dict(dict) => {
            let dest = dict.get::<Object<'a>>("D")?;
            dest_page(dest, page_ids, named)
        }
        _ => None,
    }
}

fn walk_name_tree<'a>(
    pdf: &'a Pdf,
    tree: Dict<'a>,
    page_ids: &[ObjectIdentifier],
    out: &mut HashMap<String, Option<usize>>,
    depth: u8,
) {
    if depth > 12 {
        return;
    }
    if let Some(names) = tree.get::<Array<'a>>("Names") {
        let mut items = names.raw_iter();
        while let (Some(key), Some(value)) = (items.next(), items.next()) {
            let Some(key_obj) = resolve_object(pdf, key) else {
                continue;
            };
            let key = match key_obj {
                Object::String(s) => decode_pdf_text(s.as_bytes()),
                Object::Name(n) => n.as_str().to_string(),
                _ => continue,
            };
            let Some(value_obj) = resolve_object(pdf, value) else {
                continue;
            };
            let empty = HashMap::new();
            let page = dest_page(value_obj, page_ids, &empty);
            out.insert(key, page);
        }
    }
    if let Some(kids) = tree.get::<Array<'a>>("Kids") {
        for kid in kids.raw_iter() {
            if let Some(Object::Dict(kid)) = resolve_object(pdf, kid) {
                walk_name_tree(pdf, kid, page_ids, out, depth + 1);
            }
        }
    }
}

fn collect_named_dests<'a>(
    pdf: &'a Pdf,
    catalog: &Dict<'a>,
    page_ids: &[ObjectIdentifier],
) -> HashMap<String, Option<usize>> {
    let mut named = HashMap::new();
    let empty = HashMap::new();
    if let Some(dests) = catalog.get::<Dict<'a>>("Dests") {
        for (name, value) in dests.entries() {
            let Some(obj) = resolve_object(pdf, value) else {
                continue;
            };
            let page = dest_page(obj, page_ids, &empty);
            named.insert(name.as_str().to_string(), page);
        }
    }
    if let Some(names) = catalog.get::<Dict<'a>>("Names")
        && let Some(tree) = names.get::<Dict<'a>>("Dests")
    {
        walk_name_tree(pdf, tree, page_ids, &mut named, 0);
    }
    named
}

fn resolve_action<'a>(
    action: Dict<'a>,
    page_ids: &[ObjectIdentifier],
    named: &HashMap<String, Option<usize>>,
) -> Option<LinkTarget> {
    let kind = action.get::<Name<'a>>("S")?;
    match kind.as_str() {
        "URI" => {
            let uri = action.get::<PdfString<'a>>("URI")?;
            let target = decode_pdf_text(uri.as_bytes());
            (!target.is_empty()).then_some(LinkTarget::Uri(target))
        }
        "GoTo" => {
            let dest = action.get::<Object<'a>>("D")?;
            Some(match dest_page(dest, page_ids, named) {
                Some(page) => LinkTarget::Page(page),
                None => LinkTarget::Unsupported,
            })
        }
        "Named" => {
            let name = action.get::<Object<'a>>("N")?;
            let page = match name {
                Object::Name(name) => named.get(name.as_str()).copied().flatten(),
                Object::String(string) => named
                    .get(&decode_pdf_text(string.as_bytes()))
                    .copied()
                    .flatten(),
                _ => None,
            };
            Some(match page {
                Some(page) => LinkTarget::Page(page),
                None => LinkTarget::Unsupported,
            })
        }
        _ => Some(LinkTarget::Unsupported),
    }
}

fn link_target<'a>(
    annot: &Dict<'a>,
    page_ids: &[ObjectIdentifier],
    named: &HashMap<String, Option<usize>>,
) -> Option<LinkTarget> {
    if let Some(dest) = annot.get::<Object<'a>>("Dest") {
        return Some(match dest_page(dest, page_ids, named) {
            Some(page) => LinkTarget::Page(page),
            None => LinkTarget::Unsupported,
        });
    }
    let action = annot.get::<Dict<'a>>("A")?;
    resolve_action(action, page_ids, named)
}

fn parse_page_links<'a>(
    pdf: &'a Pdf,
    index: usize,
    page: &hayro::hayro_syntax::page::Page<'a>,
    unit: f32,
    page_ids: &[ObjectIdentifier],
    named: &HashMap<String, Option<usize>>,
) -> Vec<Link> {
    let _ = index;
    let mut links = Vec::new();
    let Some(annots) = page.raw().get::<Array<'a>>("Annots") else {
        return links;
    };
    let transform =
        page.initial_transform(true).to_kurbo() * hayro::kurbo::Affine::scale(f64::from(unit));
    for item in annots.raw_iter() {
        let Some(obj) = resolve_object(pdf, item) else {
            continue;
        };
        let Some(annot) = obj.into_dict() else {
            continue;
        };
        let subtype = annot.get::<Name<'a>>("Subtype");
        if subtype.as_ref().map(Name::as_str) != Some("Link") {
            continue;
        }
        let Some(rect) = annot.get::<PdfRect>("Rect") else {
            continue;
        };
        let Some(target) = link_target(&annot, page_ids, named) else {
            continue;
        };
        if matches!(target, LinkTarget::Unsupported) {
            continue;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for (x, y) in [
            (rect.x0, rect.y0),
            (rect.x1, rect.y0),
            (rect.x0, rect.y1),
            (rect.x1, rect.y1),
        ] {
            let p = transform * hayro::kurbo::Point::new(x, y);
            if !p.x.is_finite() || !p.y.is_finite() {
                continue;
            }
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        if !(max_x > min_x && max_y > min_y) {
            continue;
        }
        links.push(Link {
            rect: [min_x as f32, min_y as f32, max_x as f32, max_y as f32],
            target,
        });
    }
    links
}

fn parse_outline<'a>(
    catalog: &Dict<'a>,
    page_ids: &[ObjectIdentifier],
    named: &HashMap<String, Option<usize>>,
) -> Vec<OutlineEntry> {
    fn walk<'a>(
        mut item: Option<Object<'a>>,
        depth: u16,
        page_ids: &[ObjectIdentifier],
        named: &HashMap<String, Option<usize>>,
        out: &mut Vec<OutlineEntry>,
        seen: &mut std::collections::HashSet<ObjectIdentifier>,
    ) {
        if depth > 24 {
            return;
        }
        while let Some(obj) = item.take() {
            let Some(dict) = obj.into_dict() else {
                break;
            };
            if let Some(id) = dict.obj_id()
                && !seen.insert(id)
            {
                return;
            }
            let title: SharedString = dict
                .get::<PdfString<'a>>("Title")
                .map(|s| decode_pdf_text(s.as_bytes()))
                .unwrap_or_default()
                .into();
            let page = if let Some(dest) = dict.get::<Object<'a>>("Dest") {
                dest_page(dest, page_ids, named)
            } else if let Some(action) = dict.get::<Dict<'a>>("A") {
                match resolve_action(action, page_ids, named) {
                    Some(LinkTarget::Page(page)) => Some(page),
                    _ => None,
                }
            } else {
                None
            };
            out.push(OutlineEntry { title, depth, page });
            if let Some(first) = dict.get::<Object<'a>>("First") {
                walk(Some(first), depth + 1, page_ids, named, out, seen);
            }
            item = dict.get::<Object<'a>>("Next");
        }
    }

    let mut out = Vec::new();
    let Some(outlines) = catalog.get::<Dict<'a>>("Outlines") else {
        return out;
    };
    let Some(first) = outlines.get::<Object<'a>>("First") else {
        return out;
    };
    let mut seen = std::collections::HashSet::new();
    walk(Some(first), 0, page_ids, named, &mut out, &mut seen);
    out
}

// ------------------------------------------------------------------- document

/// An opened PDF document. Cheap to share across background render tasks via `Arc`.
///
/// `Pdf` is `Send + Sync`, so rendering runs on the tile workers.
pub struct Document {
    path: PathBuf,
    pdf: Pdf,
    /// Rotated page dimensions in display points (PDF points times UserUnit),
    /// in page order. This is the single source of truth for page geometry.
    page_sizes: Vec<(f32, f32)>,
    /// UserUnit per page: how many 72-dpi points one PDF unit spans.
    user_units: Vec<f32>,
    /// Link annotations per page, in display points with top-left origin.
    links: Vec<Vec<Link>>,
    /// Flattened document outline, if the catalog has one.
    outline: Vec<OutlineEntry>,
}

impl Document {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let bytes =
            std::fs::read(&path).with_context(|| format!("Could not read {}", path.display()))?;
        let pdf = Pdf::new(bytes).map_err(|err| anyhow!("Could not parse PDF: {err:?}"))?;
        let mut page_sizes = Vec::new();
        let mut user_units = Vec::new();
        let page_ids: Vec<ObjectIdentifier> = pdf
            .pages()
            .iter()
            .filter_map(|page| page.raw().obj_id())
            .collect();
        for page in pdf.pages().iter() {
            let unit = page
                .raw()
                .get::<f32>("UserUnit")
                .filter(|unit| unit.is_finite() && *unit > 0.001 && *unit <= 1000.0)
                .unwrap_or(1.0);
            let (width, height) = page.render_dimensions();
            page_sizes.push((width * unit, height * unit));
            user_units.push(unit);
        }

        let root_id = pdf.xref().root_id();
        let catalog: Option<Dict<'_>> = pdf.xref().get(root_id);
        let empty_named = HashMap::new();
        let named = match &catalog {
            Some(catalog) if page_ids.len() == pdf.pages().len() => {
                collect_named_dests(&pdf, catalog, &page_ids)
            }
            _ => empty_named,
        };
        let mut links = Vec::with_capacity(page_sizes.len());
        for (index, page) in pdf.pages().iter().enumerate() {
            links.push(parse_page_links(
                &pdf,
                index,
                page,
                user_units[index],
                &page_ids,
                &named,
            ));
        }
        let outline = match &catalog {
            Some(catalog) if page_ids.len() == pdf.pages().len() => {
                parse_outline(catalog, &page_ids, &named)
            }
            _ => Vec::new(),
        };

        Ok(Self {
            path,
            pdf,
            page_sizes,
            user_units,
            links,
            outline,
        })
    }

    /// Link annotations on a page, in display points (top-left origin).
    pub fn links(&self, index: usize) -> &[Link] {
        self.links.get(index).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Flattened outline tree; empty when the document has none.
    pub fn outline(&self) -> &[OutlineEntry] {
        &self.outline
    }

    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled.pdf".to_string())
    }

    pub fn page_count(&self) -> usize {
        self.page_sizes.len()
    }

    /// Where this document was loaded from.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Rotated page size in display points (UserUnit applied).
    pub fn page_size(&self, index: usize) -> Option<(f32, f32)> {
        self.page_sizes.get(index).copied()
    }

    /// UserUnit of a page (1.0 for ordinary PDFs).
    pub fn user_unit(&self, index: usize) -> f32 {
        self.user_units.get(index).copied().unwrap_or(1.0)
    }

    /// Number of tile columns and rows for a page at the given output scale
    /// (output pixels per display point).
    pub fn tile_grid(&self, index: usize, out_scale: f32) -> (u16, u16) {
        let (width, height) = self.page_size(index).unwrap_or((612.0, 792.0));
        let cols = (width * out_scale).ceil() / TILE_SIZE as f32;
        let rows = (height * out_scale).ceil() / TILE_SIZE as f32;
        (
            (cols.max(1.0).ceil() as u32).min(u32::from(u16::MAX)) as u16,
            (rows.max(1.0).ceil() as u32).min(u32::from(u16::MAX)) as u16,
        )
    }

    /// Rasterize one tile of a page. `out_scale` is output pixels per display
    /// point (CSS zoom times DPR); `key.tile` selects the TILE_SIZE-aligned
    /// sub-rectangle. The returned pixels are light mode, opaque RGBA.
    ///
    /// CPU-bound: call from a worker, never from `render`.
    pub fn render_tile(
        &self,
        index: usize,
        out_scale: f32,
        tile: (u16, u16),
        resources: &mut Resources,
    ) -> Result<TileBase> {
        let (display_w, display_h) = self.page_size(index).unwrap_or((612.0, 792.0));
        let full_w = (display_w * out_scale).ceil().max(1.0) as u32;
        let full_h = (display_h * out_scale).ceil().max(1.0) as u32;
        let x0 = u32::from(tile.0) * TILE_SIZE;
        let y0 = u32::from(tile.1) * TILE_SIZE;
        if x0 >= full_w || y0 >= full_h {
            return Err(anyhow!(
                "Tile {:?} is outside page {} ({full_w}x{full_h})",
                tile,
                index + 1
            ));
        }
        let width = (full_w - x0).min(TILE_SIZE) as u16;
        let height = (full_h - y0).min(TILE_SIZE) as u16;
        self.rasterize_page(index, width, height, out_scale, (x0, y0), resources)
    }

    /// Render a full page as a thumbnail of the given pixel width. Light
    /// pixels only; the caller applies the page theme.
    pub fn render_thumbnail(
        &self,
        index: usize,
        width_px: u16,
        resources: &mut Resources,
    ) -> Result<TileBase> {
        let (display_w, display_h) = self.page_size(index).unwrap_or((612.0, 792.0));
        if display_w <= 0.0 || display_h <= 0.0 {
            return Err(anyhow!("Page {} has no area", index + 1));
        }
        let out_scale = f32::from(width_px) / display_w;
        let height_px = (display_h * out_scale).ceil().max(1.0) as u32;
        let width = width_px.max(1);
        let height = height_px.min(u32::from(u16::MAX)) as u16;
        self.rasterize_page(index, width, height, out_scale, (0, 0), resources)
    }

    /// Rasterize `[offset, offset + size)` of a page into light-mode RGBA.
    fn rasterize_page(
        &self,
        index: usize,
        width: u16,
        height: u16,
        out_scale: f32,
        offset: (u32, u32),
        resources: &mut Resources,
    ) -> Result<TileBase> {
        let page = self
            .pdf
            .pages()
            .get(index)
            .with_context(|| format!("Page {} is out of range", index + 1))?;
        let cache = RenderCache::new();
        let mut ctx = RenderContext::new(width, height);
        // Display points = PDF points * UserUnit, so the transform from PDF
        // user space to this raster carries the UserUnit factor too.
        let base_scale = out_scale * self.user_unit(index);
        let transform =
            hayro::kurbo::Affine::translate((-f64::from(offset.0), -f64::from(offset.1)))
                * hayro::kurbo::Affine::scale(f64::from(base_scale))
                * page.initial_transform(true).to_kurbo();
        render_into(
            page,
            &cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &mut ctx,
            transform,
        );
        ctx.flush();
        let mut pixmap = Pixmap::new(width, height);
        ctx.render_with(
            &mut pixmap,
            resources,
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );

        // `Pixmap` already stores premultiplied RGBA8 bytes; copy them once
        // instead of repacking every pixel field by field.
        let rgba = pixmap.data_as_u8_slice().to_vec();
        Ok(TileBase {
            width,
            height,
            rgba,
        })
    }

    /// Extract the positioned text of one page, in PDF points with a
    /// top-left, y-down origin.
    ///
    /// CPU-bound: call this from a background task, never from `render`.
    pub fn extract_text(&self, index: usize) -> Result<crate::text::PageText> {
        let page = self
            .pdf
            .pages()
            .get(index)
            .with_context(|| format!("Page {} is out of range", index + 1))?;
        Ok(crate::text::extract_page(page))
    }
}

/// Shared used by the reader so a closed tab's pool stops consuming CPU.
pub fn default_worker_count() -> u8 {
    std::thread::available_parallelism()
        .map(|count| count.get().saturating_sub(1).clamp(1, 4) as u8)
        .unwrap_or(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pdf() -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sample.pdf")
    }

    #[test]
    fn light_image_is_swizzled_into_bgra() {
        let base = TileBase {
            width: 1,
            height: 1,
            rgba: vec![10, 20, 30, 255],
        };
        let allocation = base.rgba.as_ptr();
        let image = base.into_normal();
        let bytes = image.as_bytes(0).unwrap();
        assert_eq!(allocation, bytes.as_ptr());
        assert!(Arc::ptr_eq(&image, &tone(&image, ReadingMode::Normal)));
        assert_eq!(&bytes[..4], &[30, 20, 10, 255]);
    }

    #[test]
    fn dim_multiplies_lightness() {
        assert_eq!(apply_mode(ReadingMode::Dim, 255, 255, 255), (217, 217, 217));
        assert_eq!(apply_mode(ReadingMode::Dim, 200, 100, 0), (170, 85, 0));
        // The lookup table matches the original float formula for every byte.
        let lut = dim_lut();
        for v in 0..=255u8 {
            assert_eq!(lut[usize::from(v)], (f32::from(v) * 0.85).round() as u8);
        }
    }

    #[test]
    fn dark_lookup_matches_reference_curve() {
        let mut max_diff = 0i32;
        for &r in &[0u8, 1, 15, 37, 64, 128, 190, 254, 255] {
            for &g in &[0u8, 3, 22, 64, 127, 200, 255] {
                for &b in &[0u8, 8, 40, 100, 180, 255] {
                    let fast = apply_mode(ReadingMode::Dark, r, g, b);
                    let reference = dark_pixel_reference(r, g, b);
                    let fast = [fast.0, fast.1, fast.2];
                    let reference = [reference.0, reference.1, reference.2];
                    for (a, b) in fast.into_iter().zip(reference) {
                        max_diff = max_diff.max((i32::from(a) - i32::from(b)).abs());
                    }
                }
            }
        }
        assert!(max_diff <= 1, "dark LUT drifted by {max_diff}");
    }

    #[test]
    fn mode_image_conversion_matches_pixel_mode() {
        let rgba: Vec<u8> = (0..256u32)
            .flat_map(|i| {
                let r = i as u8;
                let g = (i.wrapping_mul(3) & 255) as u8;
                let b = (i.wrapping_mul(7) & 255) as u8;
                [r, g, b, 255]
            })
            .collect();
        let base = TileBase {
            width: 16,
            height: 16,
            rgba: rgba.clone(),
        };
        for mode in ReadingMode::ALL {
            let image = base.to_image(mode);
            let bytes = image.as_bytes(0).unwrap();
            for (index, src) in rgba.as_chunks::<4>().0.iter().enumerate() {
                let (r, g, b) = apply_mode(mode, src[0], src[1], src[2]);
                assert_eq!(
                    &bytes[index * 4..index * 4 + 4],
                    &[b, g, r, 255],
                    "mode {mode:?} pixel {index}"
                );
            }
        }
    }

    #[test]
    fn highlight_mask_washes_paper_and_spares_ink_and_glyph_edges() {
        // Three grey levels in one row: paper (white), ink (black), and a
        // half-covered anti-aliased edge.
        let base = TileBase {
            width: 3,
            height: 1,
            rgba: vec![255, 255, 255, 255, 0, 0, 0, 255, 128, 128, 128, 255],
        };
        for mode in [ReadingMode::Normal, ReadingMode::Dark] {
            let source = base.to_image(mode);
            let mask =
                build_highlight_mask(&source, mode, &[[0, 0, 3, 1]], [0x12, 0x34, 0x56], 0.5)
                    .expect("mask built");
            assert_eq!((mask.x, mask.y, mask.width, mask.height), (0, 0, 3, 1));
            let bytes = mask.image.as_bytes(0).unwrap();
            // Paper takes the marker colour (stored BGRA) at full wash alpha.
            assert_eq!(bytes[3], 128, "paper alpha in {mode:?}");
            assert_eq!(&bytes[..3], &[0x56, 0x34, 0x12], "BGRA order");
            // Ink stays completely untouched.
            assert_eq!(bytes[7], 0, "ink alpha in {mode:?}");
            // Half-covered edge pixels get a partial wash, not full paper.
            assert!(bytes[11] > 0 && bytes[11] < 128, "edge alpha {}", bytes[11]);
        }
    }

    #[test]
    fn highlight_mask_crops_to_the_marked_rects() {
        let base = TileBase {
            width: 4,
            height: 2,
            rgba: [255, 255, 255, 255].repeat(8),
        };
        let source = base.to_image(ReadingMode::Sepia);
        let mask = build_highlight_mask(
            &source,
            ReadingMode::Sepia,
            &[[1, 0, 3, 1]],
            [0x12, 0x34, 0x56],
            1.0,
        )
        .expect("mask built");
        assert_eq!((mask.x, mask.y, mask.width, mask.height), (1, 0, 2, 1));
        let bytes = mask.image.as_bytes(0).unwrap();
        assert_eq!(&bytes[..3], &[0x56, 0x34, 0x12]);
        assert!(bytes[3] >= 250, "cream paper wash alpha {}", bytes[3]);
    }

    #[test]
    fn dark_inverts_lightness_while_keeping_hue() {
        // White paper becomes a warm near-black, not pure black.
        let (r, g, b) = apply_mode(ReadingMode::Dark, 255, 255, 255);
        assert!(r > g && g > b, "paper should be warm: ({r}, {g}, {b})");
        assert!(r < 60 && b < 50, "paper should be dark: ({r}, {g}, {b})");
        // Pure red stays reddish (in plain RGB inversion it would be cyan).
        let (r, g, b) = apply_mode(ReadingMode::Dark, 255, 0, 0);
        assert!(r > 200, "red channel: {r}");
        assert!(g > b, "warm hue kept: ({r}, {g}, {b})");
        // Black ink becomes light.
        let (r, g, b) = apply_mode(ReadingMode::Dark, 0, 0, 0);
        assert!(r > 240 && g > 240 && b > 240, "ink: ({r}, {g}, {b})");
    }

    #[test]
    fn sepia_maps_paper_to_cream_and_ink_to_brown() {
        let (r, g, b) = apply_mode(ReadingMode::Sepia, 255, 255, 255);
        assert!(r >= g && g > b, "cream paper: ({r}, {g}, {b})");
        assert!(b > 180, "paper stays light: ({r}, {g}, {b})");
        let (r, g, b) = apply_mode(ReadingMode::Sepia, 0, 0, 0);
        assert!(r < 40 && g < 40 && b < 40, "brown ink: ({r}, {g}, {b})");
    }

    #[test]
    fn tile_keys_keep_the_exact_raster_scale() {
        assert_eq!(out_scale_micros(1.0), 1_000_000);
        assert_eq!(out_scale_micros(1.004), 1_004_000);
        assert_eq!(out_scale_micros(1.5), 1_500_000);
        assert!((out_scale_from_micros(out_scale_micros(1.5075)) - 1.5075).abs() < 1e-6);
        let key = TileKey {
            page: 0,
            out_scale_micros: out_scale_micros(1.5075),
            tile: (0, 0),
        };
        assert!((key.out_scale() - 1.5075).abs() < 1e-6);
    }

    #[test]
    fn tile_grid_covers_the_whole_page() {
        let doc = Document::open(sample_pdf()).unwrap();
        assert!(doc.page_count() > 0);
        let out_scale = 2.0;
        let (cols, rows) = doc.tile_grid(0, out_scale);
        assert!(cols >= 1 && rows >= 1);
        let (w, h) = doc.page_size(0).unwrap();
        let full_w = (w * out_scale).ceil() as u32;
        let full_h = (h * out_scale).ceil() as u32;
        let last_x = (cols as u32 - 1) * TILE_SIZE;
        let last_y = (rows as u32 - 1) * TILE_SIZE;
        assert!(last_x < full_w && last_y < full_h);
        let mut resources = Resources::default();
        let tile = doc
            .render_tile(0, out_scale, (cols - 1, rows - 1), &mut resources)
            .unwrap();
        assert!(u32::from(tile.width) <= TILE_SIZE);
        assert!(tile.width as u32 == (full_w - last_x).min(TILE_SIZE));
        assert_eq!(
            tile.rgba.len(),
            usize::from(tile.width) * usize::from(tile.height) * 4
        );
    }

    #[test]
    fn pool_derives_from_a_cached_base_without_rerasterizing() {
        let doc = Arc::new(Document::open(sample_pdf()).unwrap());
        let key = TileKey {
            page: 0,
            out_scale_micros: 1_000_000,
            tile: (0, 0),
        };
        let mut pool = TilePool::new(1);
        let (generation, _) = pool.new_generation();
        pool.set_wanted(&HashSet::from([(RenderKind::Tile(key), ReadingMode::Dark)]));
        assert!(pool.enqueue(
            0,
            RenderRequest {
                tab_id: 42,
                kind: RenderKind::Tile(key),
                doc: doc.clone(),
                base: None,
                mode: ReadingMode::Dark,
            },
            generation,
        ));
        let first = wait_result(&pool);
        assert_eq!(first.tab_id, 42);
        assert!(first.error.is_none(), "{:?}", first.error);
        let base = first.base.clone().expect("light base returned");
        assert!(first.image.is_some());

        // Second request asks only for the Sepia derivative of that base.
        pool.set_wanted(&HashSet::from([(
            RenderKind::Tile(key),
            ReadingMode::Sepia,
        )]));
        assert!(pool.enqueue(
            0,
            RenderRequest {
                tab_id: 42,
                kind: RenderKind::Tile(key),
                doc,
                base: Some(base),
                mode: ReadingMode::Sepia,
            },
            generation,
        ));
        let second = wait_result(&pool);
        assert!(second.error.is_none());
        assert!(second.base.is_none(), "should not re-rasterize");
        assert!(second.image.is_some());
    }

    fn wait_result(pool: &TilePool) -> RenderResult {
        let start = std::time::Instant::now();
        loop {
            if let Some(result) = pool.try_recv() {
                return result;
            }
            assert!(start.elapsed().as_secs() < 30, "worker timed out");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
