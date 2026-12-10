import assert from 'node:assert/strict';
import { cp, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { createRequire, syncBuiltinESMExports } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

assert(process.argv[2], 'Pass the packaged texlive directory.');
const bundle = resolve(process.argv[2]);
const home = await mkdtemp(join(tmpdir(), 'Draftroom offline '));
const os = createRequire(import.meta.url)('node:os');
os.homedir = () => home;
syncBuiltinESMExports();
const pathKey = Object.keys(process.env).find(key => key.toLowerCase() === 'path') || 'PATH';
process.env[pathKey] = process.platform === 'win32' ? join(process.env.SystemRoot, 'System32') : '/usr/bin:/bin';
process.env.XDG_DATA_HOME = join(home, 'data');
process.env.LOCALAPPDATA = join(home, 'local');

const { toolchain, Workspace } = await import('../desktop/workspace.mjs');
const cache = join(home, 'TeX cache');
const options = { bundle, cache };
let workspace;
try {
  const tools = await toolchain(options);
  assert.equal(tools.source, 'bundled');
  assert.equal(dirname(tools.latexmk), dirname(tools.synctex));
  assert.equal(tools.env.TEXMFVAR, join(cache, 'var'));
  const project = join(home, 'Field Notes');
  await cp(fileURLToPath(new URL('../starter/', import.meta.url)), project, { recursive: true });
  workspace = await Workspace.open(project, options);

  const article = await workspace.build('main.tex', 'pdf');
  assert(article.ok, article.log);
  assert.match(article.log, /rule 'bibtex/);
  assert(article.sync);
  assert.equal((await workspace.forward('sections/observations.tex', 4, 7)).page, 2);
  assert.equal(Buffer.from(article.pdf.subarray(0, 5)).toString(), '%PDF-');

  await writeFile(join(project, 'bibliography.tex'), String.raw`\documentclass{article}
\usepackage[backend=biber]{biblatex}
\addbibresource{references.bib}
\begin{document}
\cite{oke1982}
\printbibliography
\end{document}
`);
  const bibliography = await workspace.build('bibliography.tex', 'pdf');
  assert(bibliography.ok, bibliography.log);
  assert.match(bibliography.log, /rule 'biber/);

  await writeFile(join(project, 'slides.tex'), String.raw`\documentclass{beamer}
\usepackage{fontspec,marvosym,pgfplots}
\pgfplotsset{compat=1.18}
\begin{document}
\begin{frame}{A portable build}
Symbols: \Smiley
\begin{tikzpicture}
\begin{axis}
\addplot coordinates {(0,0) (1,1)};
\end{axis}
\end{tikzpicture}
\end{frame}
\end{document}
`);
  for (const engine of ['xe', 'lua']) {
    const slides = await workspace.build('slides.tex', engine);
    assert(slides.ok, slides.log);
    assert(slides.sync);
    assert.equal(Buffer.from(slides.pdf.subarray(0, 5)).toString(), '%PDF-');
  }
  console.log('Bundled pdfLaTeX, BibTeX, Biber, XeLaTeX, LuaLaTeX and SyncTeX passed without a system TeX installation.');
} finally {
  if (workspace) await workspace.close();
  await rm(home, { recursive: true, force: true });
}
