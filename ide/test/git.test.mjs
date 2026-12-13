import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { ProjectGit } from '../desktop/git.mjs';

function git(cwd, ...args) {
  return execFileSync('git', ['-c', 'core.autocrlf=false', '-C', cwd, ...args],
    { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
}

async function tempRepo(t) {
  const parent = await mkdtemp(join(tmpdir(), 'draftroom-git-'));
  const saved = [process.env.GIT_CONFIG_GLOBAL, process.env.GIT_CONFIG_NOSYSTEM];
  t.after(async () => {
    for (const [index, key] of ['GIT_CONFIG_GLOBAL', 'GIT_CONFIG_NOSYSTEM'].entries()) {
      if (saved[index] === undefined) delete process.env[key];
      else process.env[key] = saved[index];
    }
    await rm(parent, { recursive: true, force: true });
  });
  process.env.GIT_CONFIG_GLOBAL = join(parent, 'test.gitconfig');
  process.env.GIT_CONFIG_NOSYSTEM = '1';
  await writeFile(process.env.GIT_CONFIG_GLOBAL, '[init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n');
  const folder = join(parent, 'paper draft');
  await mkdir(folder);
  return { parent, folder, project: new ProjectGit(folder) };
}

const identity = { name: 'Draftroom Test', email: 'draftroom@example.test' };

test('Git tracks literal file paths and keeps staged and working tree changes distinct', async t => {
  const { folder, project } = await tempRepo(t);
  assert.deepEqual(await project.status(), { state: 'uninitialized' });
  await project.update('init');
  await project.update('saveIdentity', identity);
  const path = '[draft] café.tex';
  await mkdir(join(folder, 'sections'));
  await writeFile(join(folder, path), 'First draft\n');
  await writeFile(join(folder, '.gitignore'), '*.aux\n');
  await writeFile(join(folder, 'output.aux'), 'Generated output\n');
  const nested = new ProjectGit(join(folder, 'sections'));
  const initial = await nested.status();
  assert.equal(initial.branch, 'main');
  assert.equal(initial.head, '');
  assert.deepEqual(initial.changes.map(file => file.path), ['.gitignore', path]);
  assert.match(await nested.diff('working', path), /\+First draft/);

  await nested.update('stage', { path });
  await nested.update('unstage', { path });
  assert.equal(await readFile(join(folder, path), 'utf8'), 'First draft\n');
  assert.equal(git(folder, 'ls-files'), '');
  await project.update('stage', { path: null });
  await writeFile(join(folder, path), 'Second draft\n');
  assert.match(await project.diff('staged', path), /\+First draft/);
  assert.match(await project.diff('working', path), /\+Second draft/);
  await project.update('commit', { message: 'Write the first draft' });
  const after = await project.status();
  assert.equal(after.history[0].subject, 'Write the first draft');
  assert.equal(after.history[0].author, identity.name);
  assert.deepEqual(after.changes, [{ path, code: 'M', area: 'working', original: undefined }]);
  assert.match(await project.diff('commit', after.history[0].hash), /\+First draft/);

  await writeFile(join(folder, path), 'First draft\n');
  git(folder, 'mv', '--', path, 'renamed draft.tex');
  const rename = (await project.status()).changes[0];
  assert.equal(rename.original, path);
  assert.equal(rename.code, 'R');
  assert.match(await project.diff('staged', rename.path), /rename from /);
  await project.update('unstage', { path: rename.path });
  assert.equal(git(folder, 'diff', '--cached'), '');
  assert.equal(await readFile(join(folder, rename.path), 'utf8'), 'First draft\n');
});

test('Git publishes, tracks remote branches and pulls only fast-forward updates', async t => {
  const { parent, folder, project } = await tempRepo(t);
  const remote = join(parent, 'upstream.git');
  const other = join(parent, 'collaborator');
  git(parent, 'init', '--bare', remote);
  await project.update('init');
  await project.update('saveIdentity', identity);
  await project.update('saveRemote', { name: 'origin', url: remote });
  await writeFile(join(folder, 'main.tex'), 'First draft\n');
  await project.update('stage', { path: null });
  await project.update('commit', { message: 'Initial draft' });
  await project.update('push', { remote: 'origin' });
  assert.equal((await project.status()).upstream, 'origin/main');

  git(parent, 'clone', remote, other);
  git(other, 'config', 'user.name', identity.name);
  git(other, 'config', 'user.email', identity.email);
  git(other, 'switch', '-c', 'review');
  await writeFile(join(other, 'review.tex'), 'Review comments\n');
  git(other, 'add', 'review.tex');
  git(other, 'commit', '-m', 'Add review');
  git(other, 'push', 'origin', 'review');
  await project.update('fetch', { remote: 'origin' });
  await project.update('switchBranch', { ref: 'refs/remotes/origin/review' });
  assert.equal((await project.status()).upstream, 'origin/review');
  assert.equal(await readFile(join(folder, 'review.tex'), 'utf8'), 'Review comments\n');
  await project.update('switchBranch', { ref: 'refs/heads/main' });
  await assert.rejects(readFile(join(folder, 'review.tex')), { code: 'ENOENT' });

  git(other, 'switch', 'main');
  await writeFile(join(other, 'main.tex'), 'Collaborator revision\n');
  git(other, 'commit', '-am', 'Revise draft');
  git(other, 'push', 'origin', 'main');
  await project.update('pull');
  assert.equal(await readFile(join(folder, 'main.tex'), 'utf8'), 'Collaborator revision\n');

  await writeFile(join(folder, 'main.tex'), 'Local revision\n');
  await project.update('stage', { path: 'main.tex' });
  await project.update('commit', { message: 'Edit locally' });
  await writeFile(join(other, 'main.tex'), 'Another collaborator revision\n');
  git(other, 'commit', '-am', 'Edit upstream');
  git(other, 'push', 'origin', 'main');
  await assert.rejects(project.update('pull'), /fast-forward/i);
  const diverged = await project.status();
  assert.equal(diverged.ahead, 1);
  assert.equal(diverged.behind, 1);
  assert.equal(await readFile(join(folder, 'main.tex'), 'utf8'), 'Local revision\n');
  assert.equal(project.working, false);
});

test('Git reports merge conflicts and stages their resolution', async t => {
  const { folder, project } = await tempRepo(t);
  await project.update('init');
  await project.update('saveIdentity', identity);
  await writeFile(join(folder, 'main.tex'), 'Initial source\n');
  await project.update('stage', { path: null });
  await project.update('commit', { message: 'Initial draft' });
  await project.update('createBranch', { name: 'revision' });
  await writeFile(join(folder, 'main.tex'), 'Revision source\n');
  await project.update('stage', { path: null });
  await project.update('commit', { message: 'Revise draft' });
  await project.update('switchBranch', { ref: 'refs/heads/main' });
  await writeFile(join(folder, 'main.tex'), 'Main branch source\n');
  await project.update('stage', { path: null });
  await project.update('commit', { message: 'Edit main draft' });
  assert.throws(() => git(folder, 'merge', 'revision'));
  assert.deepEqual((await project.status()).changes, [{ path: 'main.tex', code: 'U', area: 'working' }]);
  await writeFile(join(folder, 'main.tex'), 'Reconciled source\n');
  await project.update('stage', { path: 'main.tex' });
  await project.update('commit', { message: 'Resolve the two drafts' });
  assert.equal(git(folder, 'rev-list', '--parents', '-1', 'HEAD').split(' ').length, 3);
  assert.deepEqual((await project.status()).changes, []);
});
