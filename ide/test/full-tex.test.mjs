import assert from 'node:assert/strict';
import { access, copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { FullTexInstaller } from '../desktop/full-tex.mjs';
import { texPlatform, toolchain } from '../desktop/workspace.mjs';

const tests = { skip: !texPlatform, timeout: 20_000 };
const regional = 'https://mirrors.sukhala.in/ctan/systems/texlive/tlnet';
const singapore = 'https://sg.mirrors.cicku.me/ctan/systems/texlive/tlnet';
const illinois = 'https://ctan.math.illinois.edu/systems/texlive/tlnet';
const historic = 'https://www.texlive.info/tlnet-archive/2026/12/10/tlnet';

async function fixture(t, code) {
  const directory = await mkdtemp(join(tmpdir(), 'Draftroom full test '));
  t.after(() => rm(directory, { recursive: true, force: true, maxRetries: 4 }));
  const bundle = join(directory, 'compact');
  const bin = join(bundle, 'bin', texPlatform);
  const db = join(bundle, 'tlpkg', 'texlive.tlpdb');
  await mkdir(bin, { recursive: true });
  await mkdir(dirname(db), { recursive: true });
  await writeFile(db, 'name collection-basic\n');
  const windows = process.platform === 'win32';
  const launcher = join(bin, windows ? 'latexmk.exe' : 'latexmk');
  await writeFile(launcher, '#!/bin/sh\nexit 0\n', { mode: 0o755 });
  let script = join(bin, 'tlmgr');
  if (windows) {
    const perl = join(bundle, 'tlpkg', 'tlperl', 'bin', 'perl.exe');
    script = join(bundle, 'texmf-dist', 'scripts', 'texlive', 'tlmgr.pl');
    await mkdir(dirname(perl), { recursive: true });
    await mkdir(dirname(script), { recursive: true });
    await copyFile(process.execPath, perl);
  }
  await writeFile(script, String.raw`#!/usr/bin/env node
const assert = require('node:assert/strict');
const { appendFileSync, existsSync, writeFileSync, writeSync } = require('node:fs');
const { join } = require('node:path');
const [option, mirror, command, scheme] = process.argv.slice(2);
assert.deepEqual([option, command, scheme], ['--repository', 'install', 'scheme-full']);
appendFileSync('attempts', mirror + '\n');
function finish() {
  writeSync(1, '[1/1, 00:00/00:00] install: scheme-full [1k]\n');
  writeFileSync('tlpkg/texlive.tlpdb', 'name collection-basic\n\nname scheme-full\n');
}
` + code, { mode: 0o755 });
  return { directory, bundle, db, managed: join(directory, 'private', 'texlive') };
}

function redirect(_url, { signal }) {
  signal.throwIfAborted();
  return { ok: true, url: regional + '/tlpkg/texlive.tlpdb.sha512' };
}

async function attempts(root) {
  return (await readFile(join(root, 'attempts'), 'utf8')).trim().split('\n');
}

test('a failed or canceled install resumes privately and activates only after success', tests, async t => {
  const { directory, bundle, managed, db } = await fixture(t, String.raw`
if (!existsSync('retry')) {
  writeSync(2, 'Simulated network error\n');
  process.exitCode = 1;
} else if (!existsSync('paused')) {
  writeFileSync('paused', '');
  writeSync(1, '[1/2, 00:00/00:00] install: collection-extra [1k]\n');
  setTimeout(finish, 30_000);
} else {
  finish();
}
`);
  const states = [];
  const installer = new FullTexInstaller({
    bundle, managed, request: redirect,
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
  assert.deepEqual(await attempts(installer.stage), [regional, singapore, illinois]);

  await writeFile(join(installer.stage, 'retry'), '');
  installer.start();
  await installer.operation;
  assert.equal(installer.state.phase, 'canceled');
  await assert.rejects(access(managed));
  assert.deepEqual(await attempts(installer.stage), [regional, singapore, illinois, regional]);

  installer.start();
  await installer.operation;
  assert.equal(installer.state.phase, 'complete', installer.state.detail);
  assert(states.some(state => state.completed === 1 && state.total === 1));
  const tools = await toolchain({ managed, bundle, cache: join(directory, 'cache') });
  assert.equal(tools.source, 'managed');
  assert.equal(tools.latexmk, join(managed, 'bin', texPlatform, process.platform === 'win32' ? 'latexmk.exe' : 'latexmk'));
  assert.equal(await readFile(db, 'utf8'), 'name collection-basic\n');
});

test('a silent active transfer gets time to finish and a later stall switches mirrors', tests, async t => {
  const { bundle, managed } = await fixture(t, String.raw`
if (mirror === ${JSON.stringify(regional)}) {
  let chunks = 0;
  const transfer = setInterval(() => {
    appendFileSync(join(process.env.TMPDIR, 'large.tar.xz'), 'bytes');
    if (++chunks === 20) {
      writeFileSync('downloaded', '');
      clearInterval(transfer);
    }
  }, 100);
  setInterval(() => {}, 30_000);
} else {
  assert.equal(mirror, ${JSON.stringify(singapore)});
  assert(existsSync('downloaded'), 'The transfer must be allowed to make progress');
  finish();
}
`);
  const states = [];
  const installer = new FullTexInstaller({
    bundle, managed, request: redirect, stallTimeout: 1_500,
    onChange: state => states.push(state.phase)
  });
  installer.start();
  await installer.operation;
  assert.equal(installer.state.phase, 'complete', installer.state.detail);
  assert.deepEqual(await attempts(managed), [regional, singapore]);
  assert(states.includes('switching'));
});

test('an unavailable redirector still permits the archived TeX Live year', tests, async t => {
  const { bundle, managed } = await fixture(t, String.raw`
if (mirror !== ${JSON.stringify(historic)}) {
  writeSync(2, 'Local TeX Live (2026) is older than remote repository (2027).\n');
  process.exitCode = 1;
} else {
  finish();
}
`);
  const installer = new FullTexInstaller({
    bundle, managed, request: async () => { throw new Error('Redirector unavailable'); },
    onChange() {}
  });
  installer.start();
  await installer.operation;
  assert.equal(installer.state.phase, 'complete', installer.state.detail);
  assert.deepEqual(await attempts(managed), [singapore, regional, illinois, historic]);
});
