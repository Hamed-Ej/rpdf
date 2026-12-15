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

    /// Rasterize one page. `scale` is output pixels per PDF point; `night`
    /// applies the dim, warm reading treatment before encoding so the cached
    /// PNG already carries it.
    ///
    /// CPU-bound: call this from a background task, never from `render`.
    pub fn render_page(&self, index: usize, scale: f32, night: bool) -> Result<RenderedPage> {
        let page = self
            .pdf
            .pages()
            .get(index)
            .with_context(|| format!("Page {} is out of range", index + 1))?;

        // The cache is not `Sync` for a reason: keep one per task. A small
        // glyph cache inside it is reused when rendering consecutive pages.
        let cache = RenderCache::new();
        let mut pixmap = render(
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
        if night {
            dim_and_warm(&mut pixmap);
        }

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

/// Night reading: multiply luminance to roughly 55% and shift the hue warm by
/// scaling red least, green a little more and blue most. Pixels are opaque
/// premultiplied RGBA (the page is rasterized over white), so scaling RGB and
/// leaving alpha alone also covers embedded images.
fn dim_and_warm(pixmap: &mut hayro::vello_cpu::Pixmap) {
    const RED: f32 = 0.60;
    const GREEN: f32 = 0.55;
    const BLUE: f32 = 0.46;

    let mut tables = [[0u8; 256]; 3];
    for (table, factor) in tables.iter_mut().zip([RED, GREEN, BLUE]) {
        for value in 0..=255u8 {
            table[value as usize] = (f32::from(value) * factor).round() as u8;
        }
    }
    let [red, green, blue] = tables;

    for px in pixmap.data_mut() {
        px.r = red[px.r as usize];
        px.g = green[px.g as usize];
        px.b = blue[px.b as usize];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hayro::vello_cpu::Pixmap;
    use hayro::vello_cpu::color::PremulRgba8;

    #[test]
    fn night_dims_and_warms_paper_without_touching_alpha() {
        let mut pixmap = Pixmap::new(1, 1);
        pixmap.data_mut()[0] = PremulRgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        };
        dim_and_warm(&mut pixmap);
        let px = pixmap.data()[0];
        assert_eq!((px.r, px.g, px.b, px.a), (153, 140, 117, 255));
        // Warm: red keeps more light than green, green more than blue.
        assert!(px.r > px.g && px.g > px.b);
        // Luminance lands near 55% of the original.
        let luma = 0.2126 * f32::from(px.r) + 0.7152 * f32::from(px.g) + 0.0722 * f32::from(px.b);
        assert!((luma / 255.0 - 0.55).abs() < 0.02);
    }
}
