import { spawn } from 'node:child_process';
import { constants, writeFileSync } from 'node:fs';
import { access, cp, mkdir, mkdtemp, readFile, readdir, rename, rm, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { portableTexEnvironment, texPlatform } from './workspace.mjs';

const repository = 'https://ctan.math.illinois.edu/systems/texlive/tlnet';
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

function runManager(root, args, signal, onLine) {
  return new Promise((resolve, reject) => {
    signal.throwIfAborted();
    const command = windows
      ? join(root, 'tlpkg', 'tlperl', 'bin', 'perl.exe')
      : join(root, 'bin', texPlatform, 'tlmgr');
    const script = windows ? [join(root, 'texmf-dist', 'scripts', 'texlive', 'tlmgr.pl')] : [];
    const child = spawn(command, [...script, ...args], {
      cwd: root,
      env: portableTexEnvironment(root, root),
      stdio: ['ignore', 'pipe', 'pipe'],
      detached: !windows,
      windowsHide: true
    });
    const recent = [];
    let stopping;
    let markerError;
    const marker = join(root, managerMarker);
    function cancel() {
      if (!child.pid) return;
      if (windows) {
        const killer = spawn(join(process.env.SystemRoot, 'System32', 'taskkill.exe'),
          ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore', windowsHide: true });
        killer.on('error', () => child.kill());
        return;
      }
      try { process.kill(-child.pid, 'SIGTERM'); } catch { /* the process has already exited */ }
      stopping = setTimeout(() => {
        try { process.kill(-child.pid, 'SIGKILL'); } catch { /* the group has already exited */ }
      }, 5_000);
      stopping.unref();
    }
    for (const stream of [child.stdout, child.stderr]) {
      const lines = createInterface({ input: stream });
      lines.on('line', line => {
        recent.push(line);
        if (recent.length > 16) recent.shift();
        onLine(line);
      });
    }
    signal.addEventListener('abort', cancel, { once: true });
    child.once('error', reject);
    child.once('close', async (code, termination) => {
      signal.removeEventListener('abort', cancel);
      clearTimeout(stopping);
      try {
        await rm(marker, { force: true });
      } catch (error) {
        reject(error);
        return;
      }
      if (signal.aborted) reject(signal.reason);
      else if (markerError) reject(markerError);
      else if (code === 0) resolve();
      else reject(new Error(recent.join('\n') || 'TeX Live exited with ' + (termination || code) + '.'));
    });
    if (child.pid) {
      try {
        writeFileSync(marker, String(child.pid));
      } catch (error) {
        markerError = error;
        cancel();
      }
    }
  });
}

export class FullTexInstaller {
  constructor({ bundle, managed, onChange }) {
    this.bundle = bundle;
    this.managed = managed;
    this.onChange = onChange;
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
    const installFrom = async mirror => {
      const options = ['--repository', mirror];
      const install = [...options, 'install', 'scheme-full'];
      try {
        await runManager(stage, install, signal, reportPackage);
      } catch (error) {
        if (signal.aborted || !/tlmgr itself needs to be updated/.test(error.message)) throw error;
        await runManager(stage, [...options, 'update', '--self', '--no-restart'], signal, reportPackage);
        await runManager(stage, install, signal, reportPackage);
      }
    };
    try {
      await installFrom(repository);
    } catch (error) {
      if (signal.aborted || !/is older than remote repository/.test(error.message)) throw error;
      await installFrom(archive);
    }
    signal.throwIfAborted();
    this.change({ phase: 'finishing' });
    if (!await ready(stage)) throw new Error('The download finished without a complete Full TeX Live package database.');
    signal.throwIfAborted();
    try {
      await rename(stage, this.managed);
    } catch (error) {
      if (!await ready(this.managed)) throw error;
      await rm(stage, { recursive: true, force: true });
    }
    this.stage = undefined;
  }
}
