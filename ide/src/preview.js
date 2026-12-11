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
    this.papers = [];
    this.activePapers = new Set();
    this.loadNumber = 0;
    this.page = 1;
    this.zoom = 1;
    this.scrollTop = 0;
    this.sync = false;
    this.mark = document.createElement('span');
    this.mark.className = 'sync-mark';
    this.mark.setAttribute('aria-hidden', 'true');
    const observer = new ResizeObserver(() => this.schedule());
    observer.observe(elements.scroll);
    elements.scroll.addEventListener('scroll', () => this.schedule(), { passive: true });
    elements.holder.addEventListener('click', event => this.locate(event));
    this.updateControls();
  }

  get pages() { return this.papers.length; }

  async load(bytes, sync) {
    const loadNumber = ++this.loadNumber;
    const { getDocument, AnnotationMode } = await engine();
    const loading = getDocument({
      data: new Uint8Array(bytes), isEvalSupported: false,
      cMapUrl: new URL('./pdfjs/cmaps/', document.baseURI).href,
      standardFontDataUrl: new URL('./pdfjs/standard_fonts/', document.baseURI).href,
      wasmUrl: new URL('./pdfjs/wasm/', document.baseURI).href
    });
    let pdf;
    let firstPage;
    try {
      pdf = await loading.promise;
      firstPage = await pdf.getPage(1);
    } catch (error) {
      await loading.destroy();
      throw error;
    }
    if (loadNumber !== this.loadNumber) {
      await loading.destroy();
      return;
    }
    const previous = this.loading;
    const anchor = this.anchor();
    this.resetPapers();
    this.loading = loading;
    this.document = pdf;
    this.annotationMode = AnnotationMode.DISABLE;
    this.firstSize = firstPage.getViewport({ scale: 1 });
    this.sync = sync;

    const fragment = document.createDocumentFragment();
    // Estimate the other page sizes until PDF.js loads their page dictionaries.
    this.papers = Array.from({ length: pdf.numPages }, (_, index) => {
      const node = document.createElement('div');
      node.className = 'paper';
      node.dataset.page = index + 1;
      fragment.append(node);
      return { node, number: index + 1, size: this.firstSize, pdfPage: index === 0 ? firstPage : null };
    });
    this.elements.holder.replaceChildren(fragment);
    this.page = Math.min(this.page, this.pages);
    this.updateControls();
    this.layout(anchor);
    try {
      await this.render(this.papers[this.page - 1]);
    } finally {
      this.schedule();
      if (previous) await previous.destroy();
    }
  }

  resetPapers() {
    for (const paper of this.activePapers) this.release(paper);
    this.papers = [];
    this.clearMark();
  }

  async clear() {
    this.loadNumber += 1;
    const previous = this.loading;
    this.loading = null;
    this.document = null;
    this.resetPapers();
    this.elements.holder.replaceChildren();
    this.page = 1;
    this.zoom = 1;
    this.scrollTop = 0;
    this.sync = false;
    this.updateControls();
    if (previous) await previous.destroy();
  }

  paperAt(y) {
    let start = 0;
    let end = this.pages - 1;
    while (start < end) {
      const center = Math.floor((start + end) / 2);
      const { node } = this.papers[center];
      if (node.offsetTop + node.offsetHeight <= y) start = center + 1;
      else end = center;
    }
    return start;
  }

  anchor() {
    const { scroll } = this.elements;
    const index = this.paperAt(scroll.scrollTop);
    const node = this.papers[index]?.node;
    return {
      index,
      atTop: scroll.scrollTop === 0,
      fraction: node ? (scroll.scrollTop - node.offsetTop) / Math.max(1, node.offsetHeight) : 0,
      horizontal: (scroll.scrollLeft + scroll.clientWidth / 2) / Math.max(1, scroll.scrollWidth)
    };
  }

  restore({ index, atTop, fraction, horizontal }) {
    const { scroll } = this.elements;
    const node = this.papers[Math.min(index, this.pages - 1)].node;
    scroll.scrollTo({
      top: atTop ? 0 : node.offsetTop + fraction * node.offsetHeight,
      left: horizontal * scroll.scrollWidth - scroll.clientWidth / 2
    });
    this.scrollTop = scroll.scrollTop;
  }

  layout(anchor = this.anchor()) {
    const { holder, scroll } = this.elements;
    for (const paper of this.activePapers) this.release(paper);
    this.layoutWidth = scroll.clientWidth;
    const padding = getComputedStyle(holder);
    this.topPadding = parseFloat(padding.paddingTop);
    this.fitWidth = Math.max(100, this.layoutWidth - parseFloat(padding.paddingLeft) - parseFloat(padding.paddingRight) - 2);
    for (const paper of this.papers) {
      paper.failed = false;
      this.sizePaper(paper);
    }
    this.restore(anchor);
    this.positionMark();
  }

  sizePaper(paper) {
    const scale = Math.min(1.28, this.fitWidth / paper.size.width) * this.zoom;
    paper.viewport = paper.pdfPage?.getViewport({ scale });
    paper.node.style.width = paper.size.width * scale + 'px';
    paper.node.style.height = paper.size.height * scale + 'px';
  }

  rememberPage(paper, pdfPage) {
    if (paper.pdfPage) return;
    const size = pdfPage.getViewport({ scale: 1 });
    const changed = size.width !== paper.size.width || size.height !== paper.size.height;
    if (changed) this.readScroll();
    const anchor = changed && this.anchor();
    paper.pdfPage = pdfPage;
    paper.size = size;
    this.sizePaper(paper);
    if (anchor) this.restore(anchor);
  }

  pageBy(delta) {
    if (!this.pages) return;
    this.readScroll();
    this.clearMark();
    this.page = Math.min(this.pages, Math.max(1, this.page + delta));
    const { scroll } = this.elements;
    scroll.scrollTo({ top: this.papers[this.page - 1].node.offsetTop - this.topPadding });
    this.scrollTop = scroll.scrollTop;
    this.updateControls();
    this.schedule();
  }

  zoomBy(delta) {
    if (!this.pages) return;
    const zoom = delta ? Math.min(2, Math.max(.55, this.zoom + delta)) : 1;
    if (zoom === this.zoom) return;
    this.readScroll();
    this.zoom = zoom;
    this.layout();
    this.updateControls();
    this.schedule();
  }

  clearMark() {
    this.point = null;
    this.mark.remove();
  }

  positionMark() {
    if (!this.point) return;
    const paper = this.papers[this.point.page - 1];
    if (!paper?.viewport) return;
    const bounds = paper.pdfPage.view;
    const [x, y] = paper.viewport.convertToViewportPoint(bounds[0] + this.point.x, bounds[3] - this.point.y);
    this.mark.style.left = x + 'px';
    this.mark.style.top = y + 'px';
    paper.node.append(this.mark);
  }

  async jump(point) {
    const paper = this.papers[point.page - 1];
    if (!paper) return;
    this.clearMark();
    this.point = point;
    const pdfPage = paper.pdfPage || await this.document.getPage(point.page);
    if (this.point !== point) return;
    this.rememberPage(paper, pdfPage);
    this.positionMark();
    this.mark.scrollIntoView({ block: 'center', inline: 'nearest' });
    this.scrollTop = this.elements.scroll.scrollTop;
    this.page = point.page;
    this.updateControls();
    this.schedule();
  }

  schedule() {
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      if (this.pages) this.drawVisible();
    });
  }

  readScroll() {
    const { scroll } = this.elements;
    const top = scroll.scrollTop;
    if (top === this.scrollTop) return;
    const bottom = top + scroll.clientHeight;
    this.page = top === 0 ? 1 : bottom >= scroll.scrollHeight - 1 ? this.pages : this.paperAt((top + bottom) / 2) + 1;
    this.scrollTop = top;
    this.updateControls();
  }

  drawVisible() {
    const { scroll } = this.elements;
    this.readScroll();
    if (this.layoutWidth !== scroll.clientWidth) this.layout();
    const overscan = scroll.clientHeight / 2;
    const first = this.paperAt(scroll.scrollTop - overscan);
    const last = this.paperAt(scroll.scrollTop + scroll.clientHeight + overscan);
    for (const paper of this.activePapers) {
      if (paper.number <= first || paper.number > last + 1) this.release(paper);
    }
    // Render the current page first, followed by nearby pages, with at most two tasks.
    const nearby = this.papers.slice(first, last + 1)
      .filter(paper => !paper.canvas && !paper.job && !paper.failed)
      .sort((a, b) => Math.abs(a.number - this.page) - Math.abs(b.number - this.page));
    const running = [...this.activePapers].filter(paper => paper.job).length;
    for (const paper of nearby.slice(0, Math.max(0, 2 - running))) {
      this.render(paper).catch(this.onError);
    }
  }

  release(paper) {
    paper.job?.task?.cancel();
    paper.job = null;
    if (paper.canvas) {
      paper.canvas.remove();
      paper.canvas.width = 0;
      paper.canvas.height = 0;
      paper.canvas = null;
    }
    paper.pdfPage?.cleanup();
    this.activePapers.delete(paper);
  }

  async render(paper) {
    const job = {};
    paper.job = job;
    this.activePapers.add(paper);
    try {
      const pdfPage = paper.pdfPage || await this.document.getPage(paper.number);
      if (paper.job !== job) return;
      this.rememberPage(paper, pdfPage);
      const { viewport } = paper;
      const pixelRatio = Math.min(window.devicePixelRatio || 1, 2, 4096 / Math.max(viewport.width, viewport.height));
      const canvas = document.createElement('canvas');
      canvas.setAttribute('role', 'img');
      canvas.setAttribute('aria-label', 'Rendered PDF page ' + paper.number);
      canvas.width = Math.ceil(viewport.width * pixelRatio);
      canvas.height = Math.ceil(viewport.height * pixelRatio);
      job.task = pdfPage.render({
        canvas, viewport, annotationMode: this.annotationMode,
        transform: [pixelRatio, 0, 0, pixelRatio, 0, 0]
      });
      await job.task.promise;
      if (paper.job !== job) return;
      paper.canvas = canvas;
      paper.node.prepend(canvas);
    } catch (error) {
      if (paper.job !== job || error.name === 'RenderingCancelledException') return;
      paper.failed = true;
      throw error;
    } finally {
      if (paper.job === job) {
        paper.job = null;
        if (!paper.canvas) this.activePapers.delete(paper);
        this.schedule();
      }
    }
  }

  locate(event) {
    if (!this.sync || !(event.target instanceof HTMLCanvasElement)) return;
    const paper = this.papers[Number(event.target.parentElement.dataset.page) - 1];
    if (paper?.canvas !== event.target) return;
    const { viewport, pdfPage } = paper;
    const rect = paper.canvas.getBoundingClientRect();
    const x = (event.clientX - rect.left) * viewport.width / rect.width;
    const y = (event.clientY - rect.top) * viewport.height / rect.height;
    const [pdfX, pdfY] = viewport.convertToPdfPoint(x, y);
    this.onSource(paper.number, pdfX - pdfPage.view[0], pdfPage.view[3] - pdfY);
  }

  updateControls() {
    const { empty, holder, count, previous, next, zoom, zoomIn, zoomOut, exportButton } = this.elements;
    holder.hidden = !this.pages;
    empty.hidden = Boolean(this.pages);
    holder.dataset.sync = String(this.sync);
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
