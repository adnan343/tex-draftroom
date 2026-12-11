import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { constants, createWriteStream } from 'node:fs';
import { access, copyFile, mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir, type, release } from 'node:os';
import { basename, delimiter, join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const [executable, outputDirectory, ...checks] = process.argv.slice(2);
assert(executable && outputDirectory, 'Pass the installed executable and evidence directory.');
const application = resolve(executable);
const evidence = resolve(outputDirectory);
const linux = process.platform === 'linux';
const windows = process.platform === 'win32';
const windowsRoot = process.env.SystemDrive || 'C:';
const macTex = ['/Library/TeX/texbin', '/usr/local/texlive', '/opt/homebrew/bin', '/usr/local/bin'];
const texDirectories = windows
  ? [windowsRoot + '/texlive', join(process.env.LOCALAPPDATA, 'texlive')]
  : ['/usr/share/texlive', '/usr/local/texlive', join(homedir(), '.local', 'share', 'texlive')];
const paths = (process.env.PATH || '').split(delimiter).filter(Boolean);
if (process.platform === 'darwin') paths.push(...macTex);
if (linux) paths.push(join(homedir(), '.local', 'bin'));
const tools = ['tex', 'latex', 'latexmk', 'pdflatex', 'xelatex', 'lualatex', 'kpsewhich'];
for (const directory of texDirectories) {
  await assert.rejects(access(directory), { code: 'ENOENT' }, 'System TeX directory: ' + directory);
}
for (const folder of new Set(paths)) {
  for (const tool of tools) {
    for (const extension of windows ? ['.exe', '.com', '.bat', '.cmd'] : ['']) {
      await assert.rejects(access(join(folder.replace(/^"|"$/g, ''), tool + extension), constants.X_OK),
        { code: 'ENOENT' }, 'System TeX command: ' + tool);
    }
  }
}
console.log('No system TeX commands or standard TeX Live directories were present before launch.');

await mkdir(evidence, { recursive: true });
const privateRun = await mkdtemp(join(tmpdir(), 'draftroom-first-launch-'));
const profile = join(privateRun, 'profile');
const scratch = join(privateRun, 'scratch');
await mkdir(scratch);
const env = { ...process.env, TMPDIR: scratch, TEMP: scratch, TMP: scratch };
for (const name of Object.keys(env)) {
  if (/^(?:ELECTRON_RUN_AS_NODE|ELECTRON_DISABLE_SANDBOX|TEXMF.*|TEXINPUTS)$/i.test(name)) delete env[name];
}

const limit = Date.now() + 160_000;
async function until(check, label) {
  let error;
  do {
    try {
      const result = await check();
      if (result) return result;
    } catch (current) {
      error = current;
    }
    await delay(120);
  } while (Date.now() < limit);
  throw new Error('Timed out waiting for ' + label, { cause: error });
}

function devTools(socket, method, params) {
  return new Promise((resolve, reject) => {
    const id = ++devTools.id;
    const timer = setTimeout(() => finish(new Error('No response to ' + method)), 3_000);
    function finish(error, result) {
      clearTimeout(timer);
      socket.removeEventListener('message', receive);
      if (error) reject(error);
      else resolve(result);
    }
    function receive(event) {
      const response = JSON.parse(event.data);
      if (response.id !== id) return;
      finish(response.error && new Error(JSON.stringify(response.error)), response.result);
    }
    socket.addEventListener('message', receive);
    socket.send(JSON.stringify({ id, method, params }));
  });
}
devTools.id = 0;

let display;
let app;
let socket;
try {
  if (linux) {
    display = spawn('Xvfb', ['-displayfd', '1', '-screen', '0', '1440x960x24', '-nolisten', 'tcp'],
      { stdio: ['ignore', 'pipe', 'inherit'] });
    const number = await new Promise((resolve, reject) => {
      display.once('error', reject);
      display.once('exit', code => reject(new Error('Xvfb exited with ' + code)));
      display.stdout.once('data', data => resolve(data.toString().trim()));
    });
    env.DISPLAY = ':' + number;
    env.GDK_BACKEND = 'x11';
  }

  const output = createWriteStream(join(evidence, 'electron.log'));
  const args = ['--user-data-dir=' + profile, '--remote-debugging-port=0', '--disable-background-networking'];
  if (linux) args.push('--ozone-platform=x11', '--disable-gpu');
  const container = linux && process.env.DRAFTROOM_TEST_CONTAINER === '1';
  if (container) args.push('--no-sandbox');
  app = spawn(application, args, { env, stdio: ['ignore', 'pipe', 'pipe'] });
  app.stdout.pipe(output, { end: false });
  app.stderr.pipe(output, { end: false });
  const exited = new Promise(resolve => {
    app.on('error', error => resolve(error.message));
    app.on('close', (code, signal) => { output.end(); resolve(String(signal || code)); });
  });
  const earlyExit = exited.then(reason => { throw new Error('The installed IDE exited before verification: ' + reason); });
  const target = await Promise.race([until(async () => {
    const [port] = (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n');
    const response = await fetch('http://127.0.0.1:' + port + '/json/list', {
      signal: AbortSignal.timeout(750)
    });
    return (await response.json()).find(target => target.type === 'page' && target.url === 'draftroom://app/index.html');
  }, 'the installed IDE window'), earlyExit]);
  socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve, { once: true });
    socket.addEventListener('error', reject, { once: true });
  });
  let current;
  try {
    await Promise.race([until(async () => {
      const result = await devTools(socket, 'Runtime.evaluate', {
        expression: `(() => {
          const element = id => document.getElementById(id);
          return {
            title: document.title,
            project: element('project-name')?.textContent.trim(),
            sourceEditor: document.querySelector('.cm-content')?.textContent.includes('Between shade') || false,
            compiler: element('toolchain')?.textContent.trim(),
            status: element('build-status')?.textContent.trim(),
            pages: element('page-count')?.textContent.trim(),
            rendered: Boolean(document.querySelector('canvas[aria-label="Rendered PDF page 1"]')),
            readyToCompile: element('compile')?.disabled === false,
            sync: element('forward')?.disabled === false
          };
        })()`,
        returnByValue: true
      });
      current = result.result.value;
      return current?.project === 'Field Notes' && current.sourceEditor && current.compiler === 'Bundled LaTeX ready'
        && /^Built in .* · 2 pages$/.test(current.status) && current.pages === '1 / 2'
        && current.rendered && current.readyToCompile && current.sync;
    }, 'the first-launch demo PDF to render using Bundled LaTeX'), earlyExit]);
  } finally {
    console.log('Last observed desktop state:', current);
  }

  const files = await readdir(scratch, { recursive: true, withFileTypes: true });
  const pdf = files.find(entry => entry.name === 'main.pdf' && basename(entry.parentPath).startsWith('preview-'));
  assert(pdf, 'The first-launch build must have written a PDF preview to disk.');
  const pdfFile = join(pdf.parentPath, pdf.name);
  assert.equal((await readFile(pdfFile)).subarray(0, 5).toString(), '%PDF-');
  assert(files.some(entry => entry.parentPath === pdf.parentPath && /^main\.synctex(?:\.gz)?$/.test(entry.name)));
  await assert.rejects(access(join(profile, 'managed-texlive')), { code: 'ENOENT' });
  await copyFile(pdfFile, join(evidence, 'Field Notes.pdf'));

  const evaluate = async expression => {
    const response = await devTools(socket, 'Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    assert(!response.exceptionDetails, JSON.stringify(response.exceptionDetails));
    return response.result.value;
  };
  let continuousPreview;
  if (checks.includes('--check-pdf-scroll') || await evaluate('Boolean(document.querySelector(".paper[data-page]"))')) {
    assert.equal(await evaluate('document.querySelectorAll(".paper[data-page]").length'), 2);
    await evaluate('document.querySelector("#preview-scroll").scrollTop = document.querySelector("#preview-scroll").scrollHeight');
    await until(() => evaluate(`document.querySelector('#page-count').textContent === '2 / 2' &&
      Boolean(document.querySelector('.paper[data-page="2"] canvas'))`), 'scrolling to the second PDF page');
    await evaluate('document.querySelector("#page-prev").click()');
    await until(() => evaluate(`document.querySelector('#page-count').textContent === '1 / 2' &&
      document.querySelector('#preview-scroll').scrollTop === 0`), 'jumping back to the first PDF page');
    continuousPreview = true;
  }

  let titleBar;
  if (checks.includes('--check-title-bar')) {
    const appearance = await evaluate('draftroom.appearance()');
    const measureToolbar = `(() => {
      const toolbar = document.querySelector('.topbar');
      const compile = document.querySelector('#compile');
      const style = getComputedStyle(toolbar);
      const overlay = navigator.windowControlsOverlay;
      return {
        platform: document.documentElement.dataset.platform,
        background: style.backgroundColor,
        drag: style.getPropertyValue('app-region'),
        compileDrag: getComputedStyle(compile).getPropertyValue('app-region'),
        overlay: overlay?.visible,
        toolbarHeight: toolbar.offsetHeight,
        toolbarLeft: document.querySelector('.identity').getBoundingClientRect().left,
        overlayArea: overlay?.getTitlebarAreaRect().toJSON(),
        compileRight: compile.getBoundingClientRect().right,
        width: window.innerWidth
      };
    })()`;
    titleBar = {};
    for (const [theme, background] of [['light', 'rgb(250, 249, 245)'], ['dark', 'rgb(29, 36, 32)']]) {
      await evaluate('draftroom.setAppearance(' + JSON.stringify(theme) + ')');
      const bar = await until(async () => {
        const value = await evaluate(measureToolbar);
        return value.background === background && value;
      }, 'the ' + theme + ' title bar');
      assert.equal(bar.platform, process.platform);
      assert.equal(bar.drag, 'drag');
      assert.equal(bar.compileDrag, 'no-drag');
      if (process.platform === 'darwin') {
        assert(bar.toolbarLeft >= 76, 'The toolbar must leave room for the macOS window controls.');
      } else {
        assert(bar.overlay, 'The native caption buttons must be visible.');
        assert.equal(bar.overlayArea.height, bar.toolbarHeight);
        assert(bar.overlayArea.width < bar.width, 'The caption buttons must reserve space.');
        assert(bar.toolbarLeft >= bar.overlayArea.left && bar.compileRight <= bar.overlayArea.right,
          'The toolbar must fit inside the window controls overlay.');
      }
      titleBar[theme] = bar;
    }
    await evaluate('draftroom.setAppearance(' + JSON.stringify(appearance) + ')');
  }

  const result = {
    platform: process.platform, architecture: process.arch, kernel: type() + ' ' + release(),
    previewPages: 2, source: 'bundled', syncTeX: true, firstLaunch: true,
    systemTeX: false, downloadedFullTeX: false, electronSandbox: !container,
    desktop: current, titleBar, continuousPreview
  };
  console.log('PASS:', JSON.stringify(result));
  await writeFile(join(evidence, 'result.json'), JSON.stringify(result, null, 2) + '\n');
  socket.close();
  app.kill();
  await exited;
} finally {
  socket?.close();
  app?.kill();
  display?.kill();
  await rm(privateRun, { recursive: true, force: true, maxRetries: 6 });
}
