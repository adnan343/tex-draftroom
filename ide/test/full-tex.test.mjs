import assert from 'node:assert/strict';
import { access, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { FullTexInstaller } from '../desktop/full-tex.mjs';
import { texPlatform, toolchain } from '../desktop/workspace.mjs';

test('a failed or canceled install resumes privately and activates Full TeX Live only after success',
  { skip: !texPlatform || process.platform === 'win32', timeout: 10_000 }, async t => {
    const directory = await mkdtemp(join(tmpdir(), 'Draftroom full test '));
    t.after(() => rm(directory, { recursive: true, force: true }));
    const bundle = join(directory, 'compact');
    const bin = join(bundle, 'bin', texPlatform);
    const db = join(bundle, 'tlpkg', 'texlive.tlpdb');
    await mkdir(bin, { recursive: true });
    await mkdir(dirname(db), { recursive: true });
    await writeFile(db, 'name collection-basic\n');
    await writeFile(join(bin, 'latexmk'), '#!/bin/sh\nexit 0\n', { mode: 0o755 });
    await writeFile(join(bin, 'tlmgr'), [
      '#!/bin/sh',
      'case "$*" in *"install scheme-full") ;; *) exit 2 ;; esac',
      'if [ ! -f ./downloaded ]; then',
      '  touch ./downloaded',
      '  echo "Simulated network error" >&2',
      '  exit 1',
      'fi',
      'if [ ! -f ./paused ]; then',
      '  touch ./paused',
      '  echo "[1/2, 00:00] install: collection-extra [1k]"',
      '  sleep 30',
      'fi',
      'echo "[1/1, 00:00] install: scheme-full [1k]"',
      'printf "name collection-basic\n\nname scheme-full\n" > tlpkg/texlive.tlpdb'
    ].join('\n'), { mode: 0o755 });
    const managed = join(directory, 'private', 'texlive');
    const states = [];
    const installer = new FullTexInstaller({
      bundle, managed,
      onChange: state => {
        states.push(state);
        if (state.total === 2) installer.cancel();
      }
    });
    assert.equal(installer.start().phase, 'preparing');
    assert.equal(installer.start().phase, 'preparing');
    await installer.operation;
    assert.equal(installer.state.phase, 'error');
    assert.match(installer.state.detail, /Simulated network error/);
    await assert.rejects(access(managed));

    installer.start();
    await installer.operation;
    assert.equal(installer.state.phase, 'canceled');
    await assert.rejects(access(managed));

    installer.start();
    await installer.operation;
    assert.equal(installer.state.phase, 'complete');
    assert(states.some(state => state.completed === 1 && state.total === 1));
    const tools = await toolchain({ managed, bundle, cache: join(directory, 'cache') });
    assert.equal(tools.source, 'managed');
    assert.equal(tools.latexmk, join(managed, 'bin', texPlatform, 'latexmk'));
    assert.equal(await readFile(db, 'utf8'), 'name collection-basic\n');
  });
