const strokes = {
  'folder-open': '<path d="M3 19h15l3-9H7l-4 9V5h6l3 3h7v2"/>',
  folder: '<path d="M3 5h6l3 3h9v11H3z"/>',
  file: '<path d="M6 3h8l4 4v14H6z M14 3v5h4 M9 12h6 M9 16h6"/>',
  tex: '<path d="M6 3h8l4 4v14H6z M14 3v5h4 M9 12h6 M12 12v5"/>',
  bib: '<path d="M6 3h8l4 4v14H6z M14 3v5h4 M10 12h4v5h-4z"/>',
  pdf: '<path d="M6 3h8l4 4v14H6z M14 3v5h4 M9 13h6 M9 16h4"/>',
  'file-plus': '<path d="M6 3h8l4 4v14H6z M14 3v5h4 M9 14h6 M12 11v6"/>',
  notebook: '<rect x="6" y="3" width="13" height="18" rx="2"/><path d="M3 7h5 M3 12h5 M3 17h5 M11 8h4 M11 12h4"/>',
  play: '<path d="m8 5 11 7-11 7z" fill="currentColor" stroke-linejoin="round"/>',
  sliders: '<path d="M4 7h16 M4 17h16"/><circle cx="9" cy="7" r="2.5"/><circle cx="15" cy="17" r="2.5"/>',
  panel: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
  monitor: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.4 1.4m11.2 11.2L19 19M5 19l1.4-1.4M17.6 6.4 19 5"/>',
  moon: '<path d="M20.9 13.7A9 9 0 0 1 10.3 3.1 9 9 0 1 0 20.9 13.7Z"/>',
  save: '<path d="M5 3h11l4 4v14H4V3z M8 3v6h8V3 M8 21v-8h8v8"/>',
  branch: '<circle cx="6" cy="5" r="2"/><circle cx="6" cy="19" r="2"/><circle cx="18" cy="6" r="2"/><path d="M6 7v10m0-2c0-6 12-2 12-7"/>',
  refresh: '<path d="M20 4v5h-5M4 20v-5h5M19.5 9a8 8 0 0 0-14-3M4.5 15a8 8 0 0 0 14 3"/>',
  'arrow-right': '<path d="M4 12h15m-6-6 6 6-6 6"/>',
  'chevron-left': '<path d="m15 6-6 6 6 6"/>',
  'chevron-right': '<path d="m9 6 6 6-6 6"/>',
  'chevron-down': '<path d="m6 9 6 6 6-6"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  minus: '<path d="M5 12h14"/>',
  download: '<path d="M12 3v12m-4-4 4 4 4-4M4 17v4h16v-4"/>',
  terminal: '<path d="m4 6 6 6-6 6m9 0h7"/>',
  x: '<path d="m6 6 12 12M18 6 6 18"/>'
};

export function icon(name) {
  const container = document.createElement('span');
  container.className = 'icon';
  container.setAttribute('aria-hidden', 'true');
  container.innerHTML = '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round">' + (strokes[name] || '') + '</svg>';
  return container;
}

export function mountIcons() {
  for (const element of document.querySelectorAll('[data-icon]')) element.prepend(icon(element.dataset.icon));
}
