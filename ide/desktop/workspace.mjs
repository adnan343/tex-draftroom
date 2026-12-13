import { execFile } from 'node:child_process';
import { constants } from 'node:fs';
import { access, copyFile, mkdir, mkdtemp, readdir, readFile, realpath, rename, rm, stat, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { basename, delimiter, dirname, extname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import { performance } from 'node:perf_hooks';
import { createHash, randomUUID } from 'node:crypto';
import { promisify } from 'node:util';

const execute = promisify(execFile);
const textExtensions = new Set(['.tex', '.ltx', '.bib', '.sty', '.cls', '.bst', '.cfg', '.def', '.txt', '.md', '.tikz', '.csv', '.json']);
const outputFile = /\.(aux|blg|fdb_latexmk|fls|log|out|synctex(?:\.gz)?|toc)$/i;
const ignoredFolder = new Set(['node_modules', '__MACOSX']);
const engines = new Map([['pdf', '-pdf'], ['xe', '-xelatex'], ['lua', '-lualatex'], ['project', null]]);
const latexmkConfig = /^\.?latexmkrc$/i;
const projectDotfiles = new Set(['.gitignore', '.gitattributes']);

export const texPlatform = {
  'linux-x64': 'x86_64-linux',
  'win32-x64': 'windows',
  'darwin-x64': 'universal-darwin',
  'darwin-arm64': 'universal-darwin'
}[process.platform + '-' + process.arch];

function isWithin(root, target) {
  const remainder = relative(root, target);
  return remainder !== '..' && !remainder.startsWith('..' + sep) && !isAbsolute(remainder);
}

function editable(file) {
  return latexmkConfig.test(basename(file)) || projectDotfiles.has(basename(file)) || textExtensions.has(extname(file).toLowerCase());
}

function portable(file) {
  return file.split(sep).join('/');
}

export function toolEnvironment() {
  const home = homedir();
  const data = process.env.XDG_DATA_HOME || join(home, '.local', 'share');
  const local = process.env.LOCALAPPDATA || join(home, 'AppData', 'Local');
  const arch = process.arch === 'arm64' ? 'aarch64' : 'x86_64';
  const bins = {
    linux: [join(home, '.local', 'bin'), join(data, 'texlive', '2026', 'bin', arch + '-linux')],
    darwin: [
      join(home, 'Library', 'Application Support', 'latex-workstation', 'bin'),
      '/Library/TeX/texbin', '/opt/homebrew/bin', '/usr/local/bin'
    ],
    win32: [join(local, 'texlive', '2026', 'bin', 'windows')]
  };
  const env = { ...process.env };
  const pathKey = Object.keys(env).find(key => key.toLowerCase() === 'path') || 'PATH';
  env[pathKey] = [...(bins[process.platform] || []), env[pathKey] || ''].join(delimiter);
  return env;
}

export async function findTool(name, env) {
  const executable = process.platform === 'win32' ? name + '.exe' : name;
  const pathKey = Object.keys(env).find(key => key.toLowerCase() === 'path') || 'PATH';
  for (const folder of env[pathKey].split(delimiter).filter(Boolean)) {
    const candidate = join(folder.replace(/^"|"$/g, ''), executable);
    try {
      await access(candidate, constants.X_OK);
      if ((await stat(candidate)).isFile()) return candidate;
    } catch { /* continue looking in PATH */ }
  }
  return null;
}

export function portableTexEnvironment(root, cache) {
  const pathKey = Object.keys(process.env).find(key => key.toLowerCase() === 'path') || 'PATH';
  const bin = join(root, 'bin', texPlatform);
  const perl = process.platform === 'win32' ? join(root, 'tlpkg', 'tlperl', 'bin') : join(root, 'perl', 'bin');
  const variables = join(cache, 'var');
  const env = {
    ...process.env,
    [pathKey]: [bin, perl, process.env[pathKey]].filter(Boolean).join(delimiter),
    TEXMFCNF: [root, join(root, 'texmf-dist', 'web2c')].join(delimiter),
    TEXMFHOME: join(cache, 'home'),
    TEXMFCONFIG: join(cache, 'config'),
    TEXMFVAR: variables,
    TEXMFCACHE: variables
  };
  if (process.platform === 'linux') {
    env.LD_LIBRARY_PATH = [join(root, 'linux-compat'), env.LD_LIBRARY_PATH].filter(Boolean).join(delimiter);
  }
  return env;
}

async function portableToolchain(root, cache, source) {
  if (!root || !texPlatform) return null;
  const bin = join(root, 'bin', texPlatform);
  const [latexmk, synctex] = await Promise.all([
    findTool('latexmk', { PATH: bin }),
    findTool('synctex', { PATH: bin })
  ]);
  if (!latexmk) return null;
  const env = portableTexEnvironment(root, cache);
  await mkdir(env.TEXMFVAR, { recursive: true });
  return { latexmk, synctex, env, source };
}

export async function toolchain({ bundle, cache, managed } = {}) {
  const full = managed && await portableToolchain(managed, join(cache, 'full'), 'managed');
  if (full) return full;
  const env = toolEnvironment();
  const [latexmk, synctex] = await Promise.all([findTool('latexmk', env), findTool('synctex', env)]);
  if (latexmk) return { latexmk, synctex, env, source: 'system' };
  return await portableToolchain(bundle, cache, 'bundled') || { latexmk, synctex, env, source: null };
}

export async function systemHasFullTex(tools) {
  if (tools.source !== 'system') return false;
  const kpsewhich = await findTool('kpsewhich', tools.env);
  if (!kpsewhich) return false;
  try {
    const { stdout } = await execute(kpsewhich, ['-var-value=TEXMFROOT'], {
      env: tools.env, windowsHide: true, timeout: 3_000
    });
    const root = stdout.trim();
    if (!isAbsolute(root)) return false;
    const database = await readFile(join(root, 'tlpkg', 'texlive.tlpdb'), 'utf8');
    return /^name scheme-full\r?$/m.test(database);
  } catch {
    return false;
  }
}

async function listFiles(root, folder = root) {
  const entries = await readdir(folder, { withFileTypes: true });
  const files = [];
  for (const entry of entries) {
    const full = join(folder, entry.name);
    if (entry.isDirectory() && !entry.name.startsWith('.') && !ignoredFolder.has(entry.name)) {
      files.push(...await listFiles(root, full));
    } else if (entry.isFile() && !outputFile.test(entry.name)
               && (!entry.name.startsWith('.') || entry.name === '.latexmkrc' || projectDotfiles.has(entry.name))) {
      files.push({ path: portable(relative(root, full)), editable: editable(full) });
    }
  }
  return files.sort((a, b) => a.path.localeCompare(b.path));
}

async function mainFile(root, files) {
  const candidates = files.filter(file => /\.(tex|ltx)$/i.test(file.path)).map(file => file.path);
  const ordered = new Set([
    ...['main.tex', 'paper.tex', 'thesis.tex'].filter(file => candidates.includes(file)),
    ...candidates.filter(file => !file.includes('/')),
    ...candidates
  ]);
  for (const file of ordered) {
    const source = (await readFile(join(root, file), 'utf8'))
      .replace(/(?<!\\)%[^\r\n]*/g, '')
      .replace(/\\begin\s*\{(verbatim\*?|Verbatim\*?|lstlisting|minted|comment|filecontents\*?)\}[\s\S]*?\\end\s*\{\1\}/g, '')
      .replace(/\\verb\b\*?(\S).*?\1/g, '');
    if (/(?<!\\)\\begin\s*\{document\}/.test(source)) return file;
  }
  return null;
}

function fields(output) {
  const block = output.split('SyncTeX result begin')[1]?.split('SyncTeX result end')[0] || '';
  const result = {};
  for (const line of block.trim().split('\n')) {
    const separator = line.indexOf(':');
    if (separator !== -1) {
      const key = line.slice(0, separator);
      if (!(key in result)) result[key] = line.slice(separator + 1).trim();
    }
  }
  return result;
}

export class Workspace {
  static async open(folder, texOptions) {
    const root = await realpath(folder);
    const scratch = await mkdtemp(join(tmpdir(), 'tex-draftroom-'));
    const work = new Workspace(root, scratch, texOptions);
    try {
      await work.refresh();
      return work;
    } catch (error) {
      await work.close();
      throw error;
    }
  }

  constructor(root, scratch, texOptions) {
    this.root = root;
    this.scratch = scratch;
    this.main = null;
    this.snapshot = null;
    this.building = false;
    this.texOptions = texOptions;
  }

  async refresh() {
    const files = await listFiles(this.root);
    this.main = await mainFile(this.root, files);
    return this.describe(files);
  }

  async describe(files) {
    files ??= await listFiles(this.root);
    const directory = this.main ? dirname(this.main) : '.';
    const hasProjectConfig = files.some(file => dirname(file.path) === directory && latexmkConfig.test(basename(file.path)));
    const defaultEngine = hasProjectConfig ? 'project' : 'pdf';
    return { name: basename(this.root), root: this.root, main: this.main, files, defaultEngine };
  }

  async resolveFile(file, cwd = this.root) {
    if (typeof file !== 'string' || !file || file.includes('\0')) throw new Error('Select a project file.');
    const target = resolve(cwd, file);
    if (!isWithin(this.root, target)) throw new Error('The file is outside the project folder.');
    const actual = await realpath(target);
    if (!isWithin(this.root, actual) || !(await stat(actual)).isFile()) {
      throw new Error('The file is outside the project or is unavailable.');
    }
    return actual;
  }

  async read(file) {
    const target = await this.resolveFile(file);
    if (!editable(target)) throw new Error('This file is a project asset.');
    return readFile(target, 'utf8');
  }

  async save(file, text, expected) {
    const target = await this.resolveFile(file);
    if (!editable(target) || typeof text !== 'string') throw new Error('This file cannot be edited.');
    if (typeof expected === 'string' && await readFile(target, 'utf8') !== expected) {
      throw new Error(basename(target) + ' changed on disk. Copy your edits, then reopen the file.');
    }
    const temporary = join(dirname(target), '.draftroom-' + randomUUID());
    try {
      const { mode } = await stat(target);
      await writeFile(temporary, text, { flag: 'wx', mode: mode & 0o777 });
      await rename(temporary, target);
    } finally {
      await rm(temporary, { force: true });
    }
  }

  async createFile(file) {
    if (typeof file !== 'string') throw new Error('Enter a filename.');
    file = file.replaceAll('\\', '/');
    if (!editable(file) || isAbsolute(file) || /[<>:"|?*\0]/.test(file)
        || file.split('/').some(segment => !segment || segment === '.' || segment === '..')) {
      throw new Error('Use a project-relative text filename, for example sections/methods.tex.');
    }
    const target = resolve(this.root, file);
    const parent = await realpath(dirname(target));
    if (!isWithin(this.root, parent)) throw new Error('The folder is outside the project.');
    await writeFile(join(parent, basename(target)), '', { flag: 'wx' });
    if (!this.main && /\.(tex|ltx)$/i.test(file)) this.main = portable(relative(this.root, target));
    return this.describe();
  }

  async build(rootFile, engine) {
    if (this.building) throw new Error('A build is already running.');
    if (!engines.has(engine)) throw new Error('Choose a LaTeX compiler.');
    this.building = true;
    const start = performance.now();
    try {
      const root = await this.resolveFile(rootFile);
      if (!/\.(tex|ltx)$/i.test(root)) throw new Error('Choose a LaTeX root file.');
      const cwd = dirname(root);
      const tools = await toolchain(this.texOptions);
      if (!tools.latexmk) {
        throw new Error('latexmk is missing. Install TeX Live or MacTeX and restart TeX Draftroom.');
      }
      const output = join(this.scratch, createHash('sha256').update([root, engine, tools.latexmk].join('\0')).digest('hex').slice(0, 16));
      await mkdir(output, { recursive: true });
      const args = ['-synctex=1', '-interaction=nonstopmode', '-file-line-error',
        '-halt-on-error', '-recorder', '-outdir=' + output];
      const flag = engines.get(engine);
      if (flag) args.push(flag);
      args.push(root);
      let log;
      try {
        const result = await execute(tools.latexmk, args, {
          cwd, env: tools.env, windowsHide: true, timeout: 180_000, maxBuffer: 4 * 1024 * 1024
        });
        log = result.stdout + result.stderr;
      } catch (error) {
        log = (error.stdout || '') + (error.stderr || '');
        return { ok: false, log: log || error.message, issues: await this.diagnostics(log, cwd),
          seconds: (performance.now() - start) / 1000 };
      }
      const stem = basename(root, extname(root));
      const pdf = await this.capturePdf(output, stem, cwd, tools);
      return { ok: true, pdf, log, issues: [], seconds: (performance.now() - start) / 1000,
        sync: Boolean(tools.synctex && this.snapshot.sync) };
    } finally {
      this.building = false;
    }
  }

  async capturePdf(output, stem, cwd, tools) {
    const file = stem + '.pdf';
    const directory = await mkdtemp(join(this.scratch, 'preview-'));
    const pdf = join(directory, file);
    let bytes;
    let sync = false;
    try {
      await copyFile(join(output, file), pdf);
      bytes = new Uint8Array(await readFile(pdf));
      for (const extension of ['.synctex.gz', '.synctex']) {
        try {
          await copyFile(join(output, stem + extension), join(directory, stem + extension));
          sync = true;
          break;
        } catch (error) {
          if (error.code !== 'ENOENT') throw error;
        }
      }
    } catch (error) {
      await rm(directory, { recursive: true, force: true });
      if (error.code === 'ENOENT') throw new Error('The build produced no PDF. Check the root file and compiler.');
      throw error;
    }
    const previous = this.snapshot;
    this.snapshot = { pdf, directory, cwd, sync, tools };
    if (previous) await rm(previous.directory, { recursive: true, force: true });
    return bytes;
  }

  async diagnostics(log, cwd) {
    const issues = [];
    const seen = new Set();
    for (const message of log.split(/\r?\n/)) {
      const found = message.match(/^(.+?\.(?:tex|ltx|sty|cls|bib)):(\d+):\s*(.+)$/i);
      if (!found) continue;
      const [, file, number, detail] = found;
      if (seen.has(message)) continue;
      seen.add(message);
      try {
        const target = await this.resolveFile(file, cwd);
        issues.push({ file: portable(relative(this.root, target)), line: Number(number), detail });
      } catch { /* TeX can report errors in packages outside the project. */ }
    }
    return issues;
  }

  async synctex(command, direction, query) {
    const snapshot = this.snapshot;
    if (!snapshot?.sync) throw new Error('Build the project with SyncTeX before jumping.');
    const { tools } = snapshot;
    if (!tools.synctex) throw new Error('The synctex command is missing from your TeX installation.');
    const args = command === 'view' ? [command, direction, query, '-o', snapshot.pdf] : [command, direction, query];
    try {
      const { stdout } = await execute(tools.synctex, args, {
        cwd: snapshot.cwd, env: tools.env, windowsHide: true, timeout: 10_000
      });
      return fields(stdout);
    } catch {
      throw new Error('SyncTeX could not find a corresponding position in the last build.');
    }
  }

  async forward(file, line, column) {
    if (!Number.isInteger(line) || line < 1 || !Number.isInteger(column) || column < 0) {
      throw new Error('Place the cursor on a source line.');
    }
    const source = await this.resolveFile(file);
    const match = await this.synctex('view', '-i', [line, column, source].join(':'));
    if (!Number(match.Page) || !Number.isFinite(Number(match.x)) || !Number.isFinite(Number(match.y))) {
      throw new Error('That line does not have a position in the last build.');
    }
    return { page: Number(match.Page), x: Number(match.x), y: Number(match.y) };
  }

  async inverse(page, x, y) {
    const snapshot = this.snapshot;
    if (!snapshot || !Number.isInteger(page) || page < 1 || !Number.isFinite(x) || !Number.isFinite(y)) {
      throw new Error('Select a position in the built PDF.');
    }
    const match = await this.synctex('edit', '-o', [page, x, y, snapshot.pdf].join(':'));
    if (!match.Input || !Number(match.Line)) throw new Error('That part of the PDF has no source position.');
    const source = await this.resolveFile(match.Input, snapshot.cwd);
    return { file: portable(relative(this.root, source)), line: Number(match.Line), column: Math.max(1, Number(match.Column) || 1) };
  }

  async close() {
    if (this.building) throw new Error('Wait for the build to finish.');
    await rm(this.scratch, { recursive: true, force: true });
  }
}
