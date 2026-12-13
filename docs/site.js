const root = document.documentElement;
const theme = document.querySelector('.theme');
const systemDark = matchMedia('(prefers-color-scheme: dark)');
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const waves = document.querySelector('.waves');
const orbit = document.querySelector('.orbit');
const context = waves.getContext('2d');
let frame;

function drawWaves() {
  frame = null;
  const bounds = waves.getBoundingClientRect();
  if (bounds.bottom < 0 || !context) return;
  const density = Math.min(devicePixelRatio, 2);
  const width = Math.round(bounds.width * density);
  const height = Math.round(bounds.height * density);
  if (waves.width !== width || waves.height !== height) {
    waves.width = width;
    waves.height = height;
  }
  const progress = reduced.matches ? 0 : Math.min(scrollY / innerHeight, 1);
  orbit.style.transform = `translateY(${progress * 55}px) rotate(${progress * 85}deg)`;
  context.setTransform(width / 1440, 0, 0, height / 432, 0, 0);
  context.clearRect(0, 0, 1440, 432);
  context.strokeStyle = getComputedStyle(waves).color;
  context.lineWidth = Math.max(.9, 1000 / bounds.width);
  context.globalAlpha = .37;
  const lines = bounds.width < 600 ? 26 : 42;
  for (let index = 0; index <= lines; index++) {
    const phase = index / lines;
    context.beginPath();
    for (let left = 0; left <= 1440; left += 6) {
      const crest = Math.exp(-(((left - 1270) / 410) ** 2));
      const right = Math.exp(-(((left - 1430) / 170) ** 2));
      const top = 333 + 122 * phase - 85 * Math.cos(left / 130 + phase * 1.4 - progress * 2.8)
        - 210 * crest * Math.cos(left / 161 - phase * 1.9 - 1.5 + progress * 2.1) - 120 * right;
      context.lineTo(left, top);
    }
    context.stroke();
  }
}

function scheduleWaves() {
  if (!frame) frame = requestAnimationFrame(drawWaves);
}

addEventListener('scroll', () => { if (!reduced.matches) scheduleWaves(); }, { passive: true });
addEventListener('resize', scheduleWaves);
reduced.addEventListener('change', scheduleWaves);

function setTheme(dark) {
  root.dataset.theme = dark ? 'dark' : 'light';
  document.querySelector('meta[name="theme-color"]').content = dark ? '#1d2420' : '#faf9f5';
  document.querySelector('.visual source').media = dark ? 'all' : 'not all';
  theme.ariaLabel = dark ? 'Switch to light mode' : 'Switch to dark mode';
  scheduleWaves();
}

let manualTheme = Boolean(root.dataset.theme);
setTheme(manualTheme ? root.dataset.theme === 'dark' : systemDark.matches);
systemDark.addEventListener('change', () => { if (!manualTheme) setTheme(systemDark.matches); });
theme.hidden = false;
theme.addEventListener('click', () => {
  manualTheme = true;
  setTheme(root.dataset.theme !== 'dark');
  try { localStorage.setItem('draftroom-theme', root.dataset.theme); } catch {}
});

const menu = document.querySelector('.menu');
const nav = document.querySelector('#navigation');
function toggleMenu(open) {
  menu.ariaExpanded = String(open);
  menu.ariaLabel = open ? 'Close navigation' : 'Open navigation';
  document.querySelector('main').inert = open;
  document.querySelector('footer').inert = open;
  if (open) nav.querySelector('a').focus();
}
menu.hidden = false;
menu.addEventListener('click', () => toggleMenu(menu.ariaExpanded !== 'true'));
document.querySelector('.bar').addEventListener('click', event => {
  if (event.target.closest('a')) toggleMenu(false);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && menu.ariaExpanded === 'true') {
    toggleMenu(false);
    menu.focus();
  }
});
matchMedia('(max-width: 760px)').addEventListener('change', () => toggleMenu(false));

const example = document.querySelector('#example');
for (const chapter of document.querySelectorAll('.chapters details')) {
  chapter.addEventListener('toggle', () => {
    if (!chapter.open) return;
    example.src = `assets/${chapter.dataset.image}.webp`;
    example.alt = chapter.dataset.alt;
  });
}
example.addEventListener('load', () => example.classList.add('changing'));
example.addEventListener('animationend', () => example.classList.remove('changing'));

const zoom = document.querySelector('#zoom');
const full = zoom.querySelector('img');
for (const screen of document.querySelectorAll('.screen')) {
  screen.addEventListener('click', () => {
    const preview = screen.querySelector('img');
    full.src = preview.currentSrc || preview.src;
    full.alt = preview.alt;
    zoom.showModal();
    zoom.scrollLeft = 0;
  });
}
zoom.addEventListener('click', event => {
  if (event.target === zoom || event.target.closest('button')) zoom.close();
});

const builds = [...document.querySelectorAll('[data-build]')];
const platform = document.querySelector('#platform');
const direct = document.querySelector('#direct');
const checksums = document.querySelector('#checksums');

function selectBuild() {
  const link = builds.find(item => item.dataset.build === platform.value);
  if (!link) return;
  direct.href = link.href;
  direct.ariaLabel = `Download TeX Draftroom for ${link.dataset.label}`;
  direct.title = link.href.split('/').pop();
}

function suggestBuild() {
  const agent = navigator.userAgent;
  if (/Android|Mobile|CrOS/i.test(agent) || (navigator.maxTouchPoints > 1 && /Macintosh/.test(agent))) return;
  if (/Windows/.test(agent) && /Win64|x64|WOW64/i.test(agent)) return 'win';
  if (/Macintosh/.test(agent)) return 'arm';
  if (/Linux/.test(agent) && /x86_64|amd64/i.test(agent)) {
    if (/Fedora/i.test(agent)) return 'rpm';
    if (/Arch Linux/i.test(agent)) return 'arch';
    return 'deb';
  }
}

const suggested = suggestBuild();
if (suggested) {
  for (const link of builds) {
    platform.add(new Option(link.dataset.label, link.dataset.build));
  }
  platform.value = suggested;
  platform.addEventListener('change', selectBuild);
  selectBuild();
  document.querySelector('#choose').hidden = true;
  document.querySelector('.quick').hidden = false;
  document.querySelector('#all-builds').hidden = false;
  if (suggested === 'arm' && navigator.userAgentData?.getHighEntropyValues) {
    navigator.userAgentData.getHighEntropyValues(['architecture']).then(({ architecture }) => {
      if (architecture === 'x86' && platform.value === suggested && !platform.matches(':focus')) {
        platform.value = 'intel';
        selectBuild();
      }
    }).catch(() => {});
  }
}

async function refreshRelease() {
  const response = await fetch('https://api.github.com/repos/adnan343/tex-draftroom/releases/latest');
  if (!response.ok) return;
  const release = await response.json();
  const version = /^ide-v(\d+\.\d+\.\d+)$/.exec(release.tag_name)?.[1];
  if (!version || release.draft || release.prerelease) return;
  const base = 'https://github.com/adnan343/tex-draftroom/releases';
  const links = [...builds, checksums];
  const urls = links.map(link => {
    const file = link.href.split('/').pop().replace(/-\d+\.\d+\.\d+-/, `-${version}-`);
    return `${base}/download/${release.tag_name}/${file}`;
  });
  const assets = new Set(release.assets.filter(asset => asset.state === 'uploaded' && asset.size > 0)
    .map(asset => asset.browser_download_url));
  if (!urls.every(url => assets.has(url))) return;
  links.forEach((link, index) => { link.href = urls[index]; });
  for (const link of document.querySelectorAll('[data-release]')) link.href = `${base}/tag/${release.tag_name}`;
  for (const label of document.querySelectorAll('[data-version]')) label.textContent = `v${version}`;
  selectBuild();
}

refreshRelease().catch(() => {});
