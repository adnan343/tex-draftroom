import assert from 'node:assert/strict';
import { cp, mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { toolchain, Workspace } from '../desktop/workspace.mjs';

const tools = await toolchain();

test('build, SyncTeX, diagnostics and last successful PDF in a project with spaces',
  { skip: !tools.latexmk || !tools.synctex, timeout: 180_000 }, async () => {
    const temporary = await mkdtemp(join(tmpdir(), 'Draftroom Test '));
    const folder = join(temporary, 'Field Notes');
    await cp(fileURLToPath(new URL('../starter/', import.meta.url)), folder, { recursive: true });
    const work = await Workspace.open(folder);
    try {
      const description = await work.describe();
      assert.equal(description.main, 'main.tex');
      assert(description.files.some(file => file.path === 'sections/observations.tex'));
      await assert.rejects(work.save('../not-a-project.tex', 'outside'), /outside the project/);

      const result = await work.build('main.tex', 'pdf');
      assert(result.ok, result.log);
      assert(result.sync);
      assert.equal(Buffer.from(result.pdf).subarray(0, 5).toString(), '%PDF-');
      const source = 'sections/observations.tex';
      const position = await work.forward(source, 4, 7);
      assert.equal(position.page, 2);
      const inverse = await work.inverse(position.page, position.x, position.y - 1);
      assert.equal(inverse.file, source);
      assert(inverse.line >= 4 && inverse.line <= 5);
      const preview = work.snapshot.pdf;
      const before = await readFile(preview);

      await work.save(source, (await work.read(source)).replace('The table', '\\unknownDraftroomCommand The table'));
      const failed = await work.build('main.tex', 'pdf');
      assert(!failed.ok, failed.log);
      assert(failed.issues.some(issue => issue.file === source && issue.line === 4), failed.log);
      assert.deepEqual(await readFile(preview), before);
      assert.equal((await work.forward(source, 4, 7)).page, 2);
    } finally {
      await work.close();
      await rm(temporary, { recursive: true, force: true });
    }
  });
