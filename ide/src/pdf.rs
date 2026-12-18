use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

#[derive(Debug, Clone, Copy)]
pub struct PageMetrics {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub struct RenderedPage {
    pub page_index: usize,
    pub scale_key: u32,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Pure-Rust in-memory PDF document backed by `hayro` + `vello_cpu`.
/// Zero Electron IPC, zero Web Workers, zero C/C++ external libraries.
pub struct PdfDocument {
    pdf: Pdf,
    metrics: Vec<PageMetrics>,
}

impl PdfDocument {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        let pdf = Pdf::new(Arc::new(bytes))
            .map_err(|e| format!("Could not parse PDF document: {e:?}"))?;
        let metrics = pdf
            .pages()
            .iter()
            .map(|page| {
                let (w, h) = page.render_dimensions();
                PageMetrics {
                    width: w.max(1.0),
                    height: h.max(1.0),
                }
            })
            .collect::<Vec<_>>();
        if metrics.is_empty() {
            return Err("PDF contains no pages.".into());
        }
        Ok(Self { pdf, metrics })
    }

    pub fn num_pages(&self) -> usize {
        self.metrics.len()
    }

    pub fn page_metrics(&self, index: usize) -> Option<PageMetrics> {
        self.metrics.get(index).copied()
    }

    pub fn all_metrics(&self) -> &[PageMetrics] {
        &self.metrics
    }

    /// Render a single page at the given pixel scale to unpremultiplied RGBA bytes.
    pub fn render_page(&self, page_index: usize, scale: f32) -> Result<RenderedPage, String> {
        let page = self
            .pdf
            .pages()
            .get(page_index)
            .ok_or_else(|| format!("Page {} out of range", page_index + 1))?;

        let (pw, ph) = page.render_dimensions();
        let max_dim = pw.max(ph).max(1.0);
        let clamped_scale = scale.clamp(0.25, 4096.0 / max_dim);

        let cache = RenderCache::new();
        let interp = InterpreterSettings::default();
        let render_settings = RenderSettings::default();
        let pixmap_settings = PixmapSettings {
            x_scale: clamped_scale,
            y_scale: clamped_scale,
            bg_color: WHITE,
        };

        let pixmap = hayro::render(page, &cache, &interp, &render_settings, &pixmap_settings);
        let width = pixmap.width() as usize;
        let height = pixmap.height() as usize;
        // Background is opaque WHITE (alpha = 255), so premultiplied RGBA8 == straight RGBA8!
        let rgba = pixmap.data_as_u8_slice().to_vec();

        Ok(RenderedPage {
            page_index,
            scale_key: (clamped_scale * 100.0).round() as u32,
            width,
            height,
            rgba,
        })
    }
}
