use std::path::PathBuf;

use anyhow::{Context as _, Result, anyhow};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};

/// A PDF page rasterized to PNG bytes, ready to hand to GPUI's image cache.
#[derive(Clone)]
pub struct RenderedPage {
    pub png: Vec<u8>,
}

/// An opened PDF document. Cheap to share across background render tasks via `Arc`.
///
/// `Pdf` is `Send + Sync`, so rendering runs on GPUI's background executor.
pub struct Document {
    path: PathBuf,
    pdf: Pdf,
    /// Rotated page dimensions in PDF points (1pt = 1/72in), in page order.
    page_sizes: Vec<(f32, f32)>,
}

impl Document {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let bytes =
            std::fs::read(&path).with_context(|| format!("Could not read {}", path.display()))?;
        let pdf = Pdf::new(bytes).map_err(|err| anyhow!("Could not parse PDF: {err:?}"))?;
        let page_sizes = pdf
            .pages()
            .iter()
            .map(|page| page.render_dimensions())
            .collect();

        Ok(Self {
            path,
            pdf,
            page_sizes,
        })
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

    /// Rotated page size in PDF points.
    pub fn page_size(&self, index: usize) -> Option<(f32, f32)> {
        self.page_sizes.get(index).copied()
    }

    /// Rasterize one page. `scale` is output pixels per PDF point.
    ///
    /// CPU-bound: call this from a background task, never from `render`.
    pub fn render_page(&self, index: usize, scale: f32) -> Result<RenderedPage> {
        let page = self
            .pdf
            .pages()
            .get(index)
            .with_context(|| format!("Page {} is out of range", index + 1))?;

        // The cache is not `Sync` for a reason: keep one per task. A small
        // glyph cache inside it is reused when rendering consecutive pages.
        let cache = RenderCache::new();
        let pixmap = render(
            page,
            &cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );

        let px_width = u32::from(pixmap.width());
        let px_height = u32::from(pixmap.height());
        let png = pixmap.into_png().map_err(|err| {
            anyhow!(
                "Could not encode page {} ({px_width}x{px_height}) as PNG: {err}",
                index + 1
            )
        })?;

        Ok(RenderedPage { png })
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
