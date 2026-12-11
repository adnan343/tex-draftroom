import { spawn } from 'node:child_process';
import { constants, writeFileSync } from 'node:fs';
import { access, cp, mkdir, mkdtemp, readFile, readdir, rename, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { portableTexEnvironment, texPlatform } from './workspace.mjs';

const repositoryPath = '/systems/texlive/tlnet';
const repositoryCheck = '/tlpkg/texlive.tlpdb.sha512';
const redirector = 'https://mirror.ctan.org' + repositoryPath;
const fallbackMirrors = [
  'https://sg.mirrors.cicku.me/ctan' + repositoryPath,
  'https://mirrors.sukhala.in/ctan' + repositoryPath,
  'https://ctan.math.illinois.edu' + repositoryPath
];
const archive = 'https://www.texlive.info/tlnet-archive/2026/12/10/tlnet';
const seedMarker = '.draftroom-bootstrap';
const managerMarker = '.draftroom-tlmgr-pid';
const pending = /^pending-(\d+)-/;
const windows = process.platform === 'win32';

function processIsRunning(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code !== 'ESRCH';
  }
}

async function ready(root) {
  try {
    await access(join(root, 'bin', texPlatform, windows ? 'latexmk.exe' : 'latexmk'), constants.X_OK);
    const database = await readFile(join(root, 'tlpkg', 'texlive.tlpdb'), 'utf8');
    return /^name scheme-full\r?$/m.test(database);
  } catch {
    return false;
  }
}

async function regionalMirror(request, signal) {
  try {
    const response = await request(redirector + repositoryCheck, {
      signal: AbortSignal.any([signal, AbortSignal.timeout(8_000)])
    });
    await response.body?.cancel();
    const url = new URL(response.url);
    if (response.ok && url.protocol === 'https:' && url.pathname.endsWith(repositoryCheck)) {
      return url.origin + url.pathname.slice(0, -repositoryCheck.length);
    }
  } catch {
    signal.throwIfAborted();
  }
  return null;
}

async function transferredFiles(directory) {
  const files = await readdir(directory, { recursive: true, withFileTypes: true });
  const entries = await Promise.all(files.filter(file => file.isFile()).map(async file => {
    const path = join(file.parentPath, file.name);
    const details = await stat(path).catch(error => {
      if (error.code !== 'ENOENT') throw error;
    });
    return [path, details?.size || 0];
  }));
  return new Map(entries);
}

async function runManager(root, args, signal, onLine, stallTimeout) {
  const downloads = await mkdtemp(join(tmpdir(), 'draftroom-tex-download-'));
  try {
    await runManagerProcess(root, args, signal, onLine, stallTimeout, downloads);
  } finally {
    await rm(downloads, { recursive: true, force: true, maxRetries: 4 });
  }
}

function runManagerProcess(root, args, signal, onLine, stallTimeout, downloads) {
  return new Promise((resolve, reject) => {
    signal.throwIfAborted();
    const command = windows
      ? join(root, 'tlpkg', 'tlperl', 'bin', 'perl.exe')
      : join(root, 'bin', texPlatform, 'tlmgr');
    const script = windows ? [join(root, 'texmf-dist', 'scripts', 'texlive', 'tlmgr.pl')] : [];
    const child = spawn(command, [...script, ...args], {
      cwd: root,
      env: { ...portableTexEnvironment(root, root), TMPDIR: downloads, TEMP: downloads, TMP: downloads },
      stdio: ['ignore', 'pipe', 'pipe'],
      detached: !windows,
      windowsHide: true
    });
    const recent = [];
    let stopping;
    let failure;
    let closed = false;
    let watching = false;
    let lastActivity = performance.now();
    let files = new Map();
    let postInstall = false;
    const marker = join(root, managerMarker);
    function cancel() {
      if (!child.pid || closed || stopping) return;
      clearInterval(watchdog);
      if (windows) {
        stopping = spawn(join(process.env.SystemRoot, 'System32', 'taskkill.exe'),
          ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore', windowsHide: true });
        stopping.on('error', () => child.kill());
        stopping.on('exit', code => { if (code !== 0) child.kill(); });
        return;
      }
      try { process.kill(-child.pid, 'SIGTERM'); } catch { /* the process has already exited */ }
      stopping = setTimeout(() => {
        try { process.kill(-child.pid, 'SIGKILL'); } catch { /* the group has already exited */ }
      }, 5_000);
      stopping.unref();
    }
    const watchdog = setInterval(async () => {
      if (watching) return;
      watching = true;
      // tlmgr can be quiet for the duration of a large archive transfer.
      const current = await transferredFiles(downloads).catch(() => null);
      watching = false;
      if (closed || stopping) return;
      if (current) {
        if ([...current].some(([path, size]) => size > (files.get(path) || 0))) {
          lastActivity = performance.now();
        }
        files = current;
      }
      if (performance.now() - lastActivity >= (postInstall ? 10 * 60_000 : stallTimeout)) {
        failure = new Error(postInstall ? 'TeX Live verification stopped responding.' :
          'The CTAN download stalled before another package could be installed.');
        cancel();
      }
    }, Math.min(5_000, stallTimeout / 4));
    watchdog.unref();
    for (const stream of [child.stdout, child.stderr]) {
      const lines = createInterface({ input: stream });
      lines.on('line', line => {
        recent.push(line);
        if (recent.length > 16) recent.shift();
        if (/^\s*\[\d+\/\d+,/.test(line)) lastActivity = performance.now();
        if (/^running (?:mktexlsr|fmtutil|updmap)\b/i.test(line)) {
          postInstall = true;
          lastActivity = performance.now();
        }
        onLine(line);
      });
    }
    signal.addEventListener('abort', cancel, { once: true });
    child.once('error', error => { failure = error; });
    child.once('close', async (code, termination) => {
      closed = true;
      signal.removeEventListener('abort', cancel);
      clearInterval(watchdog);
      if (!windows) clearTimeout(stopping);
      try {
        await rm(marker, { force: true });
      } catch (error) {
        reject(error);
        return;
      }
      if (signal.aborted) reject(signal.reason);
      else if (failure) reject(failure);
      else if (code === 0) resolve();
      else reject(new Error(recent.join('\n') || 'TeX Live exited with ' + (termination || code) + '.'));
    });
    if (child.pid) {
      try {
        writeFileSync(marker, String(child.pid));
      } catch (error) {
        failure = error;
        cancel();
      }
    }
  });
}

export class FullTexInstaller {
  constructor({ bundle, managed, onChange, request = fetch, stallTimeout = 90_000 }) {
    this.bundle = bundle;
    this.managed = managed;
    this.onChange = onChange;
    this.request = request;
    this.stallTimeout = stallTimeout;
    this.state = { phase: 'idle' };
  }

  change(state) {
    this.state = state;
    this.onChange(state);
  }

  start() {
    if (!this.bundle || !texPlatform) throw new Error('Full TeX Live requires a packaged TeX Draftroom build.');
    if (this.operation) return this.state;
    this.controller = new AbortController();
    const signal = this.controller.signal;
    this.change({ phase: 'preparing' });
    this.operation = this.install(signal).then(() => {
      this.change({ phase: 'complete' });
    }, error => {
      this.change(signal.aborted ? { phase: 'canceled' } : {
        phase: 'error',
        detail: String(error?.message || error).slice(-5_000)
      });
    }).finally(() => {
      this.operation = undefined;
      this.controller = undefined;
    });
    return this.state;
  }

  cancel() {
    if (this.controller && !this.controller.signal.aborted) {
      this.change({ phase: 'canceling' });
      this.controller.abort();
    }
    return this.state;
  }

  async claimStaging() {
    const parent = dirname(this.managed);
    await mkdir(parent, { recursive: true });
    const stage = await mkdtemp(join(parent, 'pending-' + process.pid + '-'));
    for (const entry of await readdir(parent, { withFileTypes: true })) {
      const owner = entry.name.match(pending);
      if (!entry.isDirectory() || !owner || processIsRunning(Number(owner[1]))) continue;
      const old = join(parent, entry.name);
      const manager = await readFile(join(old, managerMarker), 'utf8').catch(error => {
        if (error.code === 'ENOENT') return '';
        throw error;
      });
      if (/^[1-9]\d*$/.test(manager) && processIsRunning(Number(manager))) continue;
      const seeded = await access(join(old, seedMarker)).then(() => true, () => false);
      if (!seeded) {
        await rm(old, { recursive: true, force: true });
        continue;
      }
      const claimed = stage + '-resumed';
      try {
        await rename(old, claimed);
      } catch (error) {
        if (error.code === 'ENOENT') continue;
        await rm(stage, { recursive: true, force: true });
        throw error;
      }
      await rm(stage, { recursive: true, force: true });
      return claimed;
    }
    return stage;
  }

  async install(signal) {
    if (await ready(this.managed)) return;
    this.stage ||= await this.claimStaging();
    const stage = this.stage;
    const seeded = await access(join(stage, seedMarker)).then(() => true, () => false);
    if (!seeded) {
      try {
        await cp(this.bundle, stage, { recursive: true, verbatimSymlinks: true });
        await writeFile(join(stage, seedMarker), '', { flag: 'wx' });
      } catch (error) {
        await rm(stage, { recursive: true, force: true });
        this.stage = undefined;
        throw error;
      }
    }
    signal.throwIfAborted();
    this.change({ phase: 'downloading' });
    let lastUpdate = 0;
    const reportPackage = line => {
      const match = line.match(/^\s*\[(\d+)\/(\d+),[^\]]*\]\s+install:/);
      if (!match || signal.aborted || Date.now() - lastUpdate < 250) return;
      lastUpdate = Date.now();
      this.change({ phase: 'downloading', completed: Number(match[1]), total: Number(match[2]) });
    };
    await this.downloadPackages(stage, signal, reportPackage);
    this.change({ phase: 'finishing' });
    signal.throwIfAborted();
    try {
      await rename(stage, this.managed);
    } catch (error) {
      if (!await ready(this.managed)) throw error;
      await rm(stage, { recursive: true, force: true });
    }
    this.stage = undefined;
  }

  async downloadPackages(stage, signal, reportPackage) {
    const nearby = await regionalMirror(this.request, signal);
    signal.throwIfAborted();
    const mirrors = new Set([nearby, ...fallbackMirrors].filter(Boolean));
    const failures = [];
    for (const mirror of mirrors) {
      if (failures.length) this.change({ phase: 'switching' });
      const run = (...args) => runManager(stage, ['--repository', mirror, ...args],
        signal, reportPackage, this.stallTimeout);
      try {
        try {
          await run('install', 'scheme-full');
        } catch (error) {
          if (signal.aborted || !/tlmgr itself needs to be updated/.test(error.message)) throw error;
          await run('update', '--self', '--no-restart');
          await run('install', 'scheme-full');
        }
        if (await ready(stage)) return;
        throw new Error('TeX Live exited before installing the full package set.');
      } catch (error) {
        signal.throwIfAborted();
        if (/no space left|not enough (?:disk )?space|disk full|read-only file system|permission denied|\bE(?:ACCES|PERM|NOSPC)\b/i.test(error.message)) {
          throw error;
        }
        if (/is older than remote repository/.test(error.message)) mirrors.add(archive);
        failures.push(new URL(mirror).hostname + '\n' + error.message);
      }
    }
    throw new Error(failures.join('\n\n'));
  }
}
