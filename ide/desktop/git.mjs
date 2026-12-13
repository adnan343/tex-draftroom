import { execFile } from 'node:child_process';
import { realpath } from 'node:fs/promises';
import { basename, delimiter, join } from 'node:path';
import { promisify } from 'node:util';
import { findTool, toolEnvironment } from './workspace.mjs';

const execute = promisify(execFile);
const conflicts = new Set(['DD', 'AU', 'UD', 'UA', 'DU', 'AA', 'UU']);
const maxPatch = 256 * 1024;
const patchOptions = ['--no-ext-diff', '--no-textconv', '--no-color', '--submodule=short'];
const branchFormat = '%(refname)%00%(symref)%00%(upstream:remotename)%00%(upstream:remoteref)';

function gitEnvironment() {
  const env = toolEnvironment();
  if (process.platform === 'win32') {
    const path = Object.keys(env).find(key => key.toLowerCase() === 'path') || 'PATH';
    const installs = [env.ProgramW6432, env.ProgramFiles, env['ProgramFiles(x86)'],
      env.LOCALAPPDATA && join(env.LOCALAPPDATA, 'Programs')];
    env[path] = [env[path], ...installs.filter(Boolean).map(dir => join(dir, 'Git', 'cmd'))].join(delimiter);
  }
  // Bind Git to the open project even when the IDE was launched from a Git hook or script.
  for (const key of ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_COMMON_DIR', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY',
    'GIT_ALTERNATE_OBJECT_DIRECTORIES', 'GIT_PREFIX', 'GIT_NAMESPACE', 'GIT_CONFIG', 'GIT_CONFIG_PARAMETERS',
    'GIT_CONFIG_COUNT', 'GIT_GRAFT_FILE', 'GIT_SHALLOW_FILE', 'GIT_QUARANTINE_PATH',
    'GIT_LITERAL_PATHSPECS', 'GIT_GLOB_PATHSPECS', 'GIT_NOGLOB_PATHSPECS', 'GIT_ICASE_PATHSPECS']) delete env[key];
  return { ...env, LC_ALL: 'C', GIT_TERMINAL_PROMPT: '0' };
}

function lines(text) {
  return text.replace(/\r?\n$/, '').split(/\r?\n/).filter(Boolean);
}

function parseChanges(output) {
  const fields = output.split('\0');
  const changes = [];
  for (let index = 0; fields[index]; index++) {
    const field = fields[index];
    const code = field.slice(0, 2);
    const path = field.slice(3);
    if (conflicts.has(code)) {
      changes.push({ path, code: 'U', area: 'working' });
    } else if (code === '??') {
      changes.push({ path, code: '?', area: 'working' });
    } else {
      const original = /[RC]/.test(code) ? fields[++index] : undefined;
      if (code[0] !== ' ') changes.push({ path, original, code: code[0], area: 'staged' });
      if (code[1] !== ' ') changes.push({ path, original: /[RC]/.test(code[1]) ? original : undefined,
        code: code[1], area: 'working' });
    }
  }
  return changes;
}

export class ProjectGit {
  constructor(folder) {
    this.folder = folder;
    this.working = false;
  }

  async run(args, { cwd = this.folder, allow = [], patch = false, network = false, readOnly = false } = {}) {
    const env = gitEnvironment();
    if (readOnly) env.GIT_OPTIONAL_LOCKS = '0';
    const git = await findTool('git', env);
    if (!git) throw new Error('Install Git to use Source Control.');
    try {
      const { stdout } = await execute(git, ['--literal-pathspecs', '-c', 'color.ui=false',
        '-c', 'protocol.ext.allow=never', ...args], {
        cwd, env, windowsHide: true, timeout: network ? 120_000 : 30_000,
        maxBuffer: patch ? maxPatch : 8 * 1024 * 1024
      });
      return stdout;
    } catch (error) {
      if (allow.includes(error.code)) return error.stdout;
      if (patch && error.code === 'ERR_CHILD_PROCESS_STDIO_MAXBUFFER') {
        return (error.stdout || '').slice(0, maxPatch) + '\n\n[Diff truncated]';
      }
      if (error.killed) throw new Error('Git timed out. Refresh Source Control before retrying.');
      const detail = (error.stderr || error.stdout || '').trim()
        .replace(/(https?:\/\/)[^\s/]+@/gi, '$1');
      throw new Error(detail || 'Git could not complete the operation.');
    }
  }

  async root() {
    const env = gitEnvironment();
    if (!await findTool('git', env)) return { state: 'missing' };
    try {
      const top = await this.run(['rev-parse', '--show-toplevel'], { readOnly: true });
      return { state: 'ready', root: await realpath(top.replace(/\r?\n$/, '')) };
    } catch (error) {
      if (/not a git repository/i.test(error.message)) return { state: 'uninitialized' };
      throw error;
    }
  }

  async changes(cwd) {
    return parseChanges(await this.run(['-c', 'status.renames=true', 'status', '--porcelain=v1', '-z',
      '--untracked-files=all', '--ignore-submodules=none'], { cwd, readOnly: true }));
  }

  async branches(cwd) {
    const refs = await this.run(['for-each-ref', '--format=' + branchFormat, 'refs/heads', 'refs/remotes'],
      { cwd, readOnly: true });
    return lines(refs).map(line => line.split('\0')).filter(([, symbolic]) => !symbolic)
      .map(([ref, , remote, target]) => ({ ref, name: ref.replace(/^refs\/(heads|remotes)\//, ''), remote, target,
        local: ref.startsWith('refs/heads/') }));
  }

  async tracking(cwd) {
    const branch = (await this.run(['symbolic-ref', '--quiet', 'HEAD'], { cwd, allow: [1], readOnly: true })).trim();
    const current = branch && (await this.branches(cwd)).find(({ ref }) => ref === branch);
    return { branch: branch.replace(/^refs\/heads\//, ''), remote: current?.remote, target: current?.target };
  }

  async status() {
    const repository = await this.root();
    if (repository.state !== 'ready') return repository;
    const cwd = repository.root;
    const options = { cwd, readOnly: true };
    const [head, symbolic, upstream, branches, remotes, changes, author, email] = await Promise.all([
      this.run(['rev-parse', '--verify', '--quiet', 'HEAD'], { ...options, allow: [1] }),
      this.run(['symbolic-ref', '--quiet', 'HEAD'], { ...options, allow: [1] }),
      this.run(['rev-parse', '--abbrev-ref', '--symbolic-full-name', '@{upstream}'], { ...options, allow: [128] }),
      this.branches(cwd), this.run(['remote'], options), this.changes(cwd),
      this.run(['config', '--get', 'user.name'], { ...options, allow: [1] }),
      this.run(['config', '--get', 'user.email'], { ...options, allow: [1] })
    ]);
    const commit = head.trim();
    const tracking = upstream.trim();
    const currentRef = symbolic.trim();
    const current = branches.find(({ ref }) => ref === currentRef);
    const [counts, log] = await Promise.all([
      tracking ? this.run(['rev-list', '--left-right', '--count', 'HEAD...@{upstream}'], options) : '',
      commit ? this.run(['log', '--max-count=40', '--no-show-signature', '-z', '--format=%H%x00%s%x00%an%x00%ar', 'HEAD'], options) : ''
    ]);
    const [ahead = 0, behind = 0] = counts.trim().split(/\s+/).filter(Boolean).map(Number);
    const history = [];
    const entries = log.split('\0');
    for (let index = 0; entries[index]; index += 4) {
      const [hash, subject, author, date] = entries.slice(index, index + 4);
      history.push({ hash, subject, author, date });
    }
    return { ...repository, name: basename(cwd), parent: cwd !== this.folder,
      head: commit, branch: currentRef.replace(/^refs\/heads\//, ''),
      upstream: tracking, remote: current?.remote, target: current?.target,
      ahead, behind, branches, remotes: lines(remotes), changes, history,
      author: author.trim(), email: email.trim() };
  }

  async diff(area, path) {
    const { state, root: cwd } = await this.root();
    if (state !== 'ready') throw new Error('Open a Git repository first.');
    const options = { cwd, patch: true, readOnly: true };
    if (area === 'commit' && typeof path === 'string' && /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(path)) {
      return this.run(['show', ...patchOptions, '--format=fuller', '--first-parent', '-m', path, '--'], options);
    }
    const change = (await this.changes(cwd)).find(file => file.area === area && file.path === path);
    if (!change) throw new Error('This change is no longer present. Refresh Source Control.');
    if (change.code === '?') {
      return this.run(['diff', ...patchOptions, '--no-index', '--', '/dev/null', change.path],
        { ...options, allow: [1] });
    }
    const flags = area === 'staged' ? ['--cached'] : [];
    return this.run(['diff', ...patchOptions, ...flags, '--', ...[change.path, change.original].filter(Boolean)], options);
  }

  async update(action, data = {}) {
    if (this.working) throw new Error('Wait for the current Git operation to finish.');
    this.working = true;
    try {
      const { state, root } = await this.root();
      if (action === 'init' && state === 'uninitialized') {
        await this.run(['init']);
        return;
      }
      if (state !== 'ready') throw new Error('Open a Git repository first.');
      await this.apply(root, action, data);
    } finally {
      this.working = false;
    }
  }

  async apply(cwd, action, { path, name, message, remote, url, ref, email }) {
    const options = { cwd };
    const network = { cwd, network: true };
    const switchOptions = ['--no-overwrite-ignore', '--no-recurse-submodules'];
    if (action === 'stage' || action === 'unstage') {
      const stage = action === 'stage';
      const area = stage ? 'working' : 'staged';
      const changes = (await this.changes(cwd)).filter(file => file.area === area && (path === null || file.path === path));
      if (!changes.length) throw new Error('There are no matching changes. Refresh Source Control.');
      const paths = path === null ? ['.'] : [changes[0].path, changes[0].original].filter(Boolean);
      if (stage) return this.run(['add', '-A', '--', ...paths], options);
      const head = await this.run(['rev-parse', '--verify', '--quiet', 'HEAD'], { cwd, allow: [1] });
      return head ? this.run(['reset', '--quiet', 'HEAD', '--', ...paths], options)
        : this.run(['rm', '--cached', '-r', '-f', '--ignore-unmatch', '--', ...paths], options);
    }
    if (action === 'commit') {
      if (typeof message !== 'string' || !message.trim() || message.length > 10_000 || message.includes('\0')) {
        throw new Error('Enter a commit message of up to 10,000 characters.');
      }
      return this.run(['commit', '-m', message.trim()], options);
    }
    if (action === 'saveIdentity') {
      if (typeof name !== 'string' || !name.trim() || /[\r\n<>\0]/.test(name)
          || typeof email !== 'string' || !/^[^\s<>@\0]+@[^\s<>@\0]+$/.test(email.trim())) {
        throw new Error('Enter a name and a valid email address for your commits.');
      }
      await this.run(['config', '--local', 'user.name', name.trim()], options);
      return this.run(['config', '--local', 'user.email', email.trim()], options);
    }
    if (action === 'createBranch') {
      if (typeof name !== 'string' || !name || name.startsWith('-') || name.includes('\0')) {
        throw new Error('Enter a valid branch name.');
      }
      await this.run(['check-ref-format', 'refs/heads/' + name], options);
      return this.run(['switch', ...switchOptions, '-c', name], options);
    }
    if (action === 'switchBranch') {
      const branch = (await this.branches(cwd)).find(branch => branch.ref === ref);
      if (!branch) throw new Error('Choose an existing branch.');
      return this.run(['switch', ...switchOptions, '--no-guess', ...(branch.local ? ['--', branch.name]
        : ['--track', '--', branch.ref])], options);
    }
    if (action === 'saveRemote') {
      if (typeof name !== 'string' || !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(name) || typeof url !== 'string'
          || !url.trim() || /[\r\n\0]/.test(url)) throw new Error('Enter a remote name and repository URL.');
      const existing = lines(await this.run(['remote'], options)).includes(name);
      return this.run(['remote', existing ? 'set-url' : 'add', '--', name, url.trim()], options);
    }
    if (action === 'fetch' || action === 'pull' || action === 'push') {
      const tracking = await this.tracking(cwd);
      const chosen = action === 'fetch' ? remote : tracking.remote || remote;
      if (chosen !== '.' || action !== 'pull') {
        const names = lines(await this.run(['remote'], options));
        if (!names.includes(chosen)) throw new Error('Choose an existing remote.');
      }
      if (action === 'fetch') return this.run(['fetch', '--no-recurse-submodules', '--', chosen], network);
      if (!tracking.branch) throw new Error('Switch to a branch before pulling or pushing.');
      if (action === 'pull') {
        if (!tracking.remote || !tracking.target) throw new Error('The current branch has no upstream.');
        if (chosen !== '.') await this.run(['fetch', '--no-recurse-submodules', '--', chosen], network);
        return this.run(['merge', '--ff-only', '--no-autostash', '--no-overwrite-ignore', '--', '@{upstream}'], options);
      }
      const target = tracking.target || 'refs/heads/' + tracking.branch;
      if (!target.startsWith('refs/heads/')) throw new Error('The upstream is not a remote branch.');
      const flags = tracking.remote ? [] : ['--set-upstream'];
      return this.run(['push', '--no-force', '--no-follow-tags', '--recurse-submodules=no', ...flags,
        '--', chosen, 'HEAD:' + target], network);
    }
    throw new Error('Choose a Git operation.');
  }
}
