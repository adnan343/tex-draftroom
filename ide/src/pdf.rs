use std::cell::RefCell;
use std::sync::Arc;

use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{PixmapMut, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings};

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

struct ThreadRenderScratch {
    ctx: Option<RenderContext>,
    resources: Resources,
}

thread_local! {
    static RENDER_SCRATCH: RefCell<ThreadRenderScratch> = RefCell::new(ThreadRenderScratch {
        ctx: None,
        resources: Resources::default(),
    });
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

    /// Create a reusable `RenderCache` scoped to this document so font parsing
    /// and glyph outlines are shared across multiple page renders.
    pub fn new_render_cache(&self) -> RenderCache<'_> {
        RenderCache::new()
    }

    /// Render a single page at the given pixel scale to unpremultiplied RGBA bytes.
    pub fn render_page(&self, page_index: usize, scale: f32) -> Result<RenderedPage, String> {
        let cache = RenderCache::new();
        self.render_page_with_cache(page_index, scale, &cache)
    }

    /// Render a page reusing a document-scoped `RenderCache` and thread-local
    /// `vello_cpu::RenderContext`/`Resources` with zero intermediate RGBA copy.
    pub fn render_page_with_cache<'a>(
        &'a self,
        page_index: usize,
        scale: f32,
        cache: &RenderCache<'a>,
    ) -> Result<RenderedPage, String> {
        let page = self
            .pdf
            .pages()
            .get(page_index)
            .ok_or_else(|| format!("Page {} out of range", page_index + 1))?;

        let (pw, ph) = page.render_dimensions();
        let max_dim = pw.max(ph).max(1.0);
        let clamped_scale = scale.clamp(0.25, 4096.0 / max_dim);
        let width_u16 = ((pw * clamped_scale) as u16).max(1);
        let height_u16 = ((ph * clamped_scale) as u16).max(1);
        let width = usize::from(width_u16);
        let height = usize::from(height_u16);

        let interp = InterpreterSettings::default();
        let render_settings = RenderSettings {
            force_image_interpolation: false,
            aliasing_threshold: None,
            hinting: false,
            glyph_caching: true,
        };
        let transform = Affine::scale_non_uniform(clamped_scale as f64, clamped_scale as f64)
            * page.initial_transform(true).to_kurbo();

        let mut rgba = vec![0u8; width * height * 4];

        RENDER_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let ThreadRenderScratch { ctx: ctx_slot, resources } = &mut *scratch;
            let ctx = match ctx_slot {
                Some(existing) => {
                    existing.reset_and_resize(width_u16, height_u16);
                    existing
                }
                slot @ None => slot.insert(RenderContext::new(width_u16, height_u16)),
            };

            hayro::render_into(page, cache, &interp, &render_settings, ctx, transform);
            ctx.flush();

            // Background is opaque WHITE (alpha = 255), so premultiplied RGBA8 == straight RGBA8.
            let target = PixmapMut::new(width_u16, height_u16, &mut rgba)
                .expect("RGBA buffer matches pixmap dimensions");
            ctx.render_with(
                target,
                resources,
                RasterizerSettings {
                    target_init: TargetInit::Clear(WHITE),
                    ..Default::default()
                },
            );
        });

        Ok(RenderedPage {
            page_index,
            scale_key: (clamped_scale * 100.0).round() as u32,
            width,
            height,
            rgba,
        })
    }
}
