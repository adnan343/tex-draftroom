import worker from 'pdfjs-dist/build/pdf.worker.mjs?url';

let pdfEngine;
function engine() {
  pdfEngine ||= import('pdfjs-dist').then(module => {
    module.GlobalWorkerOptions.workerSrc = new URL(worker, document.baseURI).href;
    return module;
  });
  return pdfEngine;
}

export class Preview {
  constructor(elements, onSource, onError) {
    this.elements = elements;
    this.onSource = onSource;
    this.onError = onError;
    this.document = null;
    this.loading = null;
    this.page = 1;
    this.zoom = 1;
    this.generation = 0;
    this.sync = false;
    this.point = null;
    this.rendered = null;
    this.observer = new ResizeObserver(() => {
      cancelAnimationFrame(this.frame);
      this.frame = requestAnimationFrame(() => this.draw().catch(this.onError));
    });
    this.observer.observe(elements.scroll);
    elements.paper.addEventListener('click', event => this.locate(event));
    this.updateControls();
  }

  get pages() { return this.document?.numPages || 0; }

  async load(bytes, sync) {
    const { getDocument, AnnotationMode } = await engine();
    this.annotationMode = AnnotationMode.DISABLE;
    const loading = getDocument({
      data: new Uint8Array(bytes), isEvalSupported: false,
      cMapUrl: new URL('./pdfjs/cmaps/', globalThis.document.baseURI).href,
      standardFontDataUrl: new URL('./pdfjs/standard_fonts/', globalThis.document.baseURI).href,
      wasmUrl: new URL('./pdfjs/wasm/', globalThis.document.baseURI).href
    });
    try {
      this.document = await loading.promise;
    } catch (error) {
      await loading.destroy();
      throw error;
    }
    const previous = this.loading;
    this.loading = loading;
    this.page = Math.min(this.page, this.pages);
    this.sync = sync;
    this.point = null;
    try {
      await this.draw();
    } finally {
      if (previous) await previous.destroy();
    }
  }

  async clear() {
    this.generation += 1;
    this.task?.cancel();
    const previous = this.loading;
    this.loading = null;
    this.document = null;
    this.rendered = null;
    this.page = 1;
    this.zoom = 1;
    this.sync = false;
    this.point = null;
    this.updateControls();
    if (previous) await previous.destroy();
  }

  async pageBy(delta) {
    if (!this.document) return;
    this.page = Math.min(this.pages, Math.max(1, this.page + delta));
    this.point = null;
    await this.draw();
    this.elements.scroll.scrollTo({ top: 0 });
  }

  async zoomBy(delta) {
    this.zoom = delta ? Math.min(2, Math.max(.55, this.zoom + delta)) : 1;
    await this.draw();
  }

  async jump(point) {
    if (!this.document || point.page > this.pages) return;
    this.page = point.page;
    this.point = point;
    await this.draw();
    this.elements.mark.scrollIntoView({ block: 'center', inline: 'nearest' });
  }

  async draw() {
    if (!this.document) return;
    const renderId = ++this.generation;
    this.task?.cancel();
    const page = await this.document.getPage(this.page);
    if (renderId !== this.generation) return;
    const standard = page.getViewport({ scale: 1 });
    const padding = getComputedStyle(this.elements.holder);
    const inset = parseFloat(padding.paddingLeft) + parseFloat(padding.paddingRight);
    const fit = Math.max(100, this.elements.scroll.clientWidth - inset - 2) / standard.width;
    const viewport = page.getViewport({ scale: Math.min(1.28, fit) * this.zoom });
    const pixelRatio = Math.min(window.devicePixelRatio || 1, 2, 4096 / Math.max(viewport.width, viewport.height));
    const canvas = document.createElement('canvas');
    canvas.id = 'pdf-canvas';
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', 'Rendered PDF page ' + this.page);
    canvas.width = Math.ceil(viewport.width * pixelRatio);
    canvas.height = Math.ceil(viewport.height * pixelRatio);
    canvas.style.width = viewport.width + 'px';
    canvas.style.height = viewport.height + 'px';
    const task = page.render({
      canvas, viewport, annotationMode: this.annotationMode,
      transform: [pixelRatio, 0, 0, pixelRatio, 0, 0]
    });
    this.task = task;
    try {
      await task.promise;
    } catch (error) {
      if (error.name === 'RenderingCancelledException' || renderId !== this.generation) return;
      throw error;
    }
    if (renderId !== this.generation) return;
    this.elements.canvas.replaceWith(canvas);
    this.elements.canvas = canvas;
    this.rendered = { page: this.page, viewport, bounds: page.view };
    this.updateControls();
    const mark = this.elements.mark;
    mark.hidden = !this.point;
    if (this.point) {
      const [x, y] = viewport.convertToViewportPoint(page.view[0] + this.point.x, page.view[3] - this.point.y);
      mark.style.left = x + 'px';
      mark.style.top = y + 'px';
    }
  }

  locate(event) {
    if (!this.sync || !this.rendered || event.target !== this.elements.canvas) return;
    const { bounds, viewport, page } = this.rendered;
    const rect = this.elements.canvas.getBoundingClientRect();
    const [pdfX, pdfY] = viewport.convertToPdfPoint(event.clientX - rect.left, event.clientY - rect.top);
    this.onSource(page, pdfX - bounds[0], bounds[3] - pdfY);
  }

  updateControls() {
    const { empty, holder, paper, count, previous, next, zoom, zoomIn, zoomOut, exportButton } = this.elements;
    holder.hidden = !this.pages;
    empty.hidden = Boolean(this.pages);
    paper.dataset.sync = String(this.sync);
    count.textContent = this.pages ? this.page + ' / ' + this.pages : '– / –';
    zoom.textContent = this.zoom === 1 ? 'Fit' : Math.round(this.zoom * 100) + '%';
    previous.disabled = this.page <= 1;
    next.disabled = this.page >= this.pages;
    zoom.disabled = !this.pages;
    zoomIn.disabled = !this.pages || this.zoom >= 2;
    zoomOut.disabled = !this.pages || this.zoom <= .55;
    exportButton.disabled = !this.pages;
  }
}
