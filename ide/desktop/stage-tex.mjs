import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { access, chmod, copyFile, cp, mkdir, mkdtemp, readdir, readFile, rename, rm, stat, symlink, writeFile } from 'node:fs/promises';
import { availableParallelism, tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';

export const texPlatform = {
  'linux-x64': 'x86_64-linux',
  'win32-x64': 'windows',
  'darwin-x64': 'universal-darwin',
  'darwin-arm64': 'universal-darwin'
}[process.platform + '-' + process.arch];

const tinytexArchives = {
  linux: ['2026.12.04', 'linux-x86_64', 'tar.xz', '4623bb08cc7f7e591005d057f926d88b037bc8693222eb577140122a5a6058ea'],
  win32: ['2026.12.04', 'windows', 'exe', '4637f6112755e605ff26c2144e64b3e2642148d9d294838e493ab812c047811b'],
  // This snapshot pairs Biber 2.21 with BibLaTeX 3.21. Its arm64 Biber supports macOS 14.2.
  darwin: ['2026.08', 'darwin', 'tar.xz', 'e13dda7bb0bb509c99b514dd975980b5006579e70e34c2ddd9b9b5688a728053']
};
const perlVersion = '5.42.2';
const perlName = 'perl-' + perlVersion + '.tar.xz';
const perlSource = 'https://www.cpan.org/src/5.0/' + perlName;
const perlHash = '0a585eeb9e363c0f80482ddb3571625250c2c86aeb408853e8ea50805cfb14bb';
const libcryptName = 'libxcrypt-4.4.38.tar.xz';
const libcryptSource = 'https://github.com/besser82/libxcrypt/releases/download/v4.4.38/' + libcryptName;
const libcryptHash = '80304b9c306ea799327f01d9a7549bdb28317789182631f1b54f4511b4206dd6';
const repository = 'https://ctan.math.illinois.edu/systems/texlive/tlnet';
const extraPackages = ['ieeetran', 'libertinus', 'libertinus-type1', 'marvosym', 'pgfplots', 'synctex'];
const trimVersion = 'trim-v7';

const optionalTinyTexPackages = [
  'roboto', 'libertine', 'tex-gyre', 'newtx', 'stix', 'tipa', 'ucs', 'mhchem',
  'koma-script', 'xypic', 'doclicense', 'fontawesome5', 'palatino', 'ncntrsbk',
  'apacite', 'polyglossia', 'inconsolata', 'revtex4-1', 'latex-lab', 'latexindent',
  'ae', 'memoir', 'lipsum', 'charter', 'langsci', 'achemso', 'fmtcount', 'ntgclass',
  'fpl', 'ly1', 'eurosym', 'datetime', 'mdframed', 'catoptions', 'mathalpha',
  'urlbst', 'ltxkeys', 'texcount', 'babel-french', 'colorprofiles', 'zapfchan',
  'luamml', 'extsizes', 'tabu', 'esvect', 'tikzfill', 'mnras', 'tufte-latex',
  'thumbpdf', 'xwatermark', 'bookman', 'avantgar', 'mathpazo', 'chemgreek',
  'chemformula'
];

const keptBabelLocales = new Set([
  'en', 'de', 'fr', 'es', 'it', 'pt', 'nl', 'pl', 'sv', 'da', 'no', 'fi', 'cs', 'ru', 'el', 'tr', 'la'
]);

const keptBiblatexLbx = new Set([
  'english', 'american', 'british', 'australian', 'canadian', 'newzealand', 'ukenglish', 'usenglish',
  'german', 'ngerman', 'austrian', 'naustrian', 'swissgerman', 'nswissgerman',
  'french', 'spanish', 'italian', 'portuguese', 'brazilian', 'dutch', 'polish',
  'swedish', 'danish', 'norwegian', 'nynorsk', 'finnish', 'czech', 'russian', 'greek', 'turkish', 'latin'
]);

const keptPerlUnicoreLib = new Set(['Perl', 'Gc']);

function run(program, args, options = {}) {
  execFileSync(program, args, { stdio: 'inherit', windowsHide: true, ...options });
}

async function checksum(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

async function download(directory, name, url, digest) {
  const file = join(directory, name);
  if (await checksum(file).catch(error => error.code === 'ENOENT' ? null : Promise.reject(error)) === digest) return file;
  const scratch = await mkdtemp(join(directory, 'incoming-'));
  try {
    const incoming = join(scratch, name);
    run('curl', ['--fail', '--location', '--silent', '--show-error', '--retry', '3', '--max-time', '300', '--output', incoming, url]);
    if (await checksum(incoming) !== digest) throw new Error('SHA-256 mismatch for ' + name);
    await rename(incoming, file);
    return file;
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
}

async function buildPerl(directory, destination) {
  const archive = await download(directory, perlName, perlSource, perlHash);
  const scratch = await mkdtemp(join(tmpdir(), 'draftroom-perl-'));
  try {
    run('tar', ['-xf', archive, '-C', scratch]);
    const source = join(scratch, 'perl-' + perlVersion);
    const prefix = join(scratch, 'install');
    const options = {
      cwd: source,
      env: process.platform === 'darwin' ? { ...process.env, MACOSX_DEPLOYMENT_TARGET: '13.0' } : process.env
    };
    run('sh', ['Configure', '-des', '-Dprefix=' + prefix, '-Duserelocatableinc', '-Uuseshrplib', '-Dman1dir=none', '-Dman3dir=none'], options);
    run('make', ['-j' + Math.min(availableParallelism(), 4)], options);
    run('make', ['install'], options);
    await cp(prefix, join(destination, 'perl'), { recursive: true, verbatimSymlinks: true });
    for (const file of ['Artistic', 'Copying']) {
      await copyFile(join(source, file), join(destination, 'perl', file));
    }
    if (process.platform === 'linux') {
      await buildLibcrypt(directory, destination, join(prefix, 'bin', 'perl'));
    }
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
}

async function buildLibcrypt(directory, destination, perl) {
  const archive = await download(directory, libcryptName, libcryptSource, libcryptHash);
  const scratch = await mkdtemp(join(tmpdir(), 'draftroom-libcrypt-'));
  try {
    run('tar', ['-xf', archive, '-C', scratch]);
    const cwd = join(scratch, 'libxcrypt-4.4.38');
    const prefix = join(scratch, 'install');
    const options = { cwd, env: { ...process.env, PERL: perl } };
    run('./configure', ['--prefix=' + prefix, '--disable-static', '--disable-werror', '--enable-obsolete-api=glibc'], options);
    run('make', ['-j' + Math.min(availableParallelism(), 4)], { cwd });
    run('make', ['install'], { cwd });
    const compatibility = join(destination, 'linux-compat');
    await mkdir(compatibility);
    await copyFile(join(prefix, 'lib', 'libcrypt.so.1'), join(compatibility, 'libcrypt.so.1'));
    for (const file of ['COPYING.LIB', 'LICENSING']) {
      await copyFile(join(cwd, file), join(compatibility, file));
    }
    await copyFile(archive, join(compatibility, libcryptName));
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
}

async function removeMatchingFiles(directory, predicate) {
  let entries;
  try {
    entries = await readdir(directory, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    const full = join(directory, entry.name);
    if (entry.isDirectory()) {
      await removeMatchingFiles(full, predicate);
    } else if (entry.isFile() && predicate(entry.name, full)) {
      await rm(full, { force: true });
    }
  }
}

async function removeBrokenSymlinks(directory) {
  let entries;
  try {
    entries = await readdir(directory, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    const full = join(directory, entry.name);
    if (entry.isSymbolicLink()) {
      const ok = await stat(full).then(() => true, () => false);
      if (!ok) {
        await rm(full, { force: true });
      }
    } else if (entry.isDirectory()) {
      await removeBrokenSymlinks(full);
    }
  }
}

/**
 * Trims non-runtime bloat and optional niche font/class packages from the staged TinyTeX tree
 * while keeping pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, SyncTeX, latexmk, tlmgr,
 * Field Notes, Beamer, IEEEtran, pgfplots, and common scientific article packages working offline.
 * All removed TeX Live packages remain cleanly installable via Full TeX Live (`tlmgr`).
 */
export async function trimTexTree(root, env) {
  const windows = process.platform === 'win32';
  const bin = join(root, 'bin', texPlatform);

  const runTlmgr = args => {
    if (windows) {
      const perlBin = join(root, 'tlpkg', 'tlperl', 'bin');
      run(join(perlBin, 'perl.exe'), [join(root, 'texmf-dist', 'scripts', 'texlive', 'tlmgr.pl'), ...args], { env });
    } else {
      run(join(bin, 'tlmgr'), args, { env });
    }
  };

  // Remove optional/niche TinyTeX packages cleanly via tlmgr so texlive.tlpdb stays consistent
  try {
    const tlpdb = await readFile(join(root, 'tlpkg', 'texlive.tlpdb'), 'utf8');
    const installed = new Set();
    for (const line of tlpdb.split(/\r?\n/)) {
      if (line.startsWith('name ')) installed.add(line.slice(5).trim());
    }
    const toRemove = optionalTinyTexPackages.filter(pkg => installed.has(pkg));
    if (toRemove.length > 0) {
      runTlmgr(['remove', '--force', ...toRemove]);
    }
  } catch { /* ignore if tlmgr remove unavailable */ }

  // Refresh font maps after removing optional font packages
  try {
    if (windows) {
      const perlBin = join(root, 'tlpkg', 'tlperl', 'bin');
      run(join(perlBin, 'perl.exe'), [join(root, 'texmf-dist', 'scripts', 'texlive', 'updmap.pl'), '--sys'], { env });
    } else {
      run(join(bin, 'updmap-sys'), [], { env });
    }
  } catch { /* updmap optional */ }

  // Remove documentation, dtx sources, AFM/Metafont sources, unused DVI/plain formats, and stale caches
  for (const rel of [
    'texmf-dist/doc',
    'texmf-dist/source',
    'texmf-dist/fonts/afm',
    'texmf-dist/fonts/source',
    'texmf-dist/fonts/pk',
    'texmf-dist/fonts/type1/public/amsfonts/cyrillic',
    'texmf-dist/fonts/tfm/public/amsfonts/cyrillic',
    'texmf-dist/dvips',
    'texmf-dist/tex/generic/pgf/graphdrawing',
    'texmf-dist/tex/luatex/luaotfload/fontloader-reference.lua',
    'texmf-dist/tex/luatex/luaotfload/luaotfload-characters.lua',
    'tlpkg/texlive-catalogue-only.tlpdb',
    'tlpkg/tlpobj',
    'texmf-var/fonts/map/dvips',
    'texmf-var/fonts/map/pdftex/updmap/pdftex_ndl14.map',
    'texmf-var/web2c/luatex',
    'texmf-var/web2c/luahbtex/luahbtex.fmt',
    'texmf-var/web2c/xetex/xetex.fmt',
    'texmf-var/web2c/pdftex/latex.fmt',
    'texmf-var/web2c/pdftex/pdftex.fmt',
    'texmf-var/web2c/pdftex/pdfetex.fmt',
    'texmf-var/web2c/pdftex/etex.fmt',
    'texmf-var/web2c/tex',
    'texmf-var/web2c/metafont',
    'texmf-var/web2c/updmap.log',
    'texmf-var/web2c/tlmgr-commands.log',
    'texmf-var/web2c/tlmgr.log'
  ]) {
    await rm(join(root, rel), { recursive: true, force: true });
  }

  // Note: updmap-sys already symlinks pdftex.map -> pdftex_dl14.map on Unix, so keep both intact.

  // Remove stale cached remote CTAN tlpdb files (keep local tlpkg/texlive.tlpdb!)
  for (const entry of await readdir(join(root, 'tlpkg')).catch(() => [])) {
    if (entry.startsWith('texlive.tlpdb.main.')) {
      await rm(join(root, 'tlpkg', entry), { force: true });
    }
  }

  // Remove unpacked luaotfload fontloader source fragments already amalgamated into fontloader-20*.lua
  const luaotfloadDir = join(root, 'texmf-dist', 'tex', 'luatex', 'luaotfload');
  for (const entry of await readdir(luaotfloadDir).catch(() => [])) {
    if (entry.startsWith('fontloader-') && entry.endsWith('.lua') &&
        !/^fontloader-20\d\d-/.test(entry) && entry !== 'fontloader-basics-gen.lua') {
      await rm(join(luaotfloadDir, entry), { force: true });
    }
  }

  // Keep major Babel locales and drop ~250 exotic locale ini subdirs (restored by Full TeX Live)
  const babelLocaleDir = join(root, 'texmf-dist', 'tex', 'generic', 'babel', 'locale');
  for (const entry of await readdir(babelLocaleDir, { withFileTypes: true }).catch(() => [])) {
    if (entry.isDirectory() && !keptBabelLocales.has(entry.name)) {
      await rm(join(babelLocaleDir, entry.name), { recursive: true, force: true });
    }
  }

  // Keep major BibLaTeX localization files (restored by Full TeX Live)
  const biblatexLbxDir = join(root, 'texmf-dist', 'tex', 'latex', 'biblatex', 'lbx');
  for (const entry of await readdir(biblatexLbxDir).catch(() => [])) {
    if (entry.endsWith('.lbx') && !keptBiblatexLbx.has(entry.slice(0, -4))) {
      await rm(join(biblatexLbxDir, entry), { force: true });
    }
  }

  // Trim non-Latin / exotic encodings and display weights of libertinus-type1 (keep T1/OT1/TS1 core)
  const libertinusUnused = name =>
    /(?:-(?:t2a|t2b|t2c|lgr|ly1|osf|tosf|sup|inf)|-sc-|Display|Semibold|Mono-(?:Bold|Italic))/.test(name);
  for (const sub of [
    'texmf-dist/fonts/type1/public/libertinus-type1',
    'texmf-dist/fonts/tfm/public/libertinus-type1',
    'texmf-dist/fonts/vf/public/libertinus-type1',
    'texmf-dist/fonts/enc/dvips/libertinus-type1'
  ]) {
    await removeMatchingFiles(join(root, sub), name => libertinusUnused(name));
  }
  // Prune orphaned hashed `.enc` files in libertinus-type1 no longer referenced by kept `.pfb`/`.tfm`
  try {
    const keptPfb = new Set(await readdir(join(root, 'texmf-dist', 'fonts', 'type1', 'public', 'libertinus-type1')));
    const keptTfm = new Set(await readdir(join(root, 'texmf-dist', 'fonts', 'tfm', 'public', 'libertinus-type1')));
    const libMapPath = join(root, 'texmf-dist', 'fonts', 'map', 'dvips', 'libertinus-type1', 'libertinus.map');
    const libMap = await readFile(libMapPath, 'utf8');
    const usedEnc = new Set();
    for (const line of libMap.split(/\r?\n/)) {
      const m = line.match(/^(\S+)\s+.*<\[(\S+\.enc)\s+<(\S+\.pfb)/);
      if (m && keptPfb.has(m[3]) && (keptTfm.has(m[1] + '.tfm') || keptTfm.has(m[1].replace(/--base$/, '') + '.tfm'))) {
        usedEnc.add(m[2]);
      }
    }
    if (usedEnc.size > 0) {
      const encDir = join(root, 'texmf-dist', 'fonts', 'enc', 'dvips', 'libertinus-type1');
      for (const entry of await readdir(encDir).catch(() => [])) {
        if (entry.endsWith('.enc') && !usedEnc.has(entry)) {
          await rm(join(encDir, entry), { force: true });
        }
      }
    }
  } catch { /* ignore if libertinus map absent */ }

  // Trim rare Computer Modern display/novelty Type1 faces (keep all standard cmr/cmbx/cmti/cmsl/cmss/cmtt/cmmi/cmsy/cmex)
  await removeMatchingFiles(join(root, 'texmf-dist', 'fonts', 'type1', 'public', 'amsfonts', 'cm'), name =>
    /^(?:cmdunh|cmff|cmfi|cmfib|cmu10|cmvtt|cmtcsc)/.test(name)
  );

  // Trim niche Latin Modern Type1/TFM/OpenType novelty faces (keep all standard Roman/Bold/Italic/Slanted/Sans/Mono/Math)
  await removeMatchingFiles(join(root, 'texmf-dist', 'fonts', 'type1', 'public', 'lm'), name =>
    /^(?:lmdun|lmu10|lmssq|lmssdc|lmssdo|lmssbo|lmtk|lmtl|lmvt|lmtcs|lmcsco|lmbo|lmbxo|lmtto|lmro(?:5|6|7|8|9|12|17))/.test(name)
  );
  await removeMatchingFiles(join(root, 'texmf-dist', 'fonts', 'tfm', 'public', 'lm'), name =>
    /^(?:t5|l7x|qx|cs|texnansi)-|(?:dunh|ssq|ssdc|vtt|vtk|vtl|tl|tk|tcsc|csco|bxo)/.test(name)
  );
  await removeMatchingFiles(join(root, 'texmf-dist', 'fonts', 'opentype', 'public', 'lm'), name =>
    /^(?:lmromandunh|lmromanunsl|lmromandemi|lmmonocaps|lmmonolt|lmmonoprop|lmsansdemicond|lmsansquot|lmromanslant(?:7|8|9|12|17))/.test(name)
  );

  // Deduplicate luatex -> luahbtex symlink on Unix and drop compile-time/bitmap/plain-tex binaries
  const ext = windows ? '.exe' : '';
  for (const unusedBin of [
    'teckit_compile', 'gftodvi', 'gftopk', 'gftype', 'pktogf', 'pktype', 'mft', 'afm2tfm',
    'dvips', 'mf', 'mf-nowin', 'inimf', 'tex', 'initex'
  ]) {
    await rm(join(bin, unusedBin + ext), { force: true });
  }
  if (!windows) {
    const luatexPath = join(bin, 'luatex');
    const luahbtexPath = join(bin, 'luahbtex');
    if (await access(luahbtexPath).then(() => true, () => false)) {
      await rm(luatexPath, { force: true });
      await symlink('luahbtex', luatexPath);
    }
  }

  // Trim non-runtime Perl source tarball, compile-time CORE headers/libperl.a, docs, tests,
  // and unused Unicode/Collate/Encode modules on Linux and macOS (arch-agnostic).
  if (!windows) {
    for (const entry of await readdir(join(root, 'perl')).catch(() => [])) {
      if (entry.startsWith('perl-') && entry.endsWith('.tar.xz')) {
        await rm(join(root, 'perl', entry), { force: true });
      }
    }

    const perlLibRoot = join(root, 'perl', 'lib');
    for (const ver of await readdir(perlLibRoot).catch(() => [])) {
      const verDir = join(perlLibRoot, ver);
      const perlRemovals = [
        'pods', 'Test', 'Test2', 'TAP', 'CPAN', 'CPAN.pm', 'ExtUtils', 'perl5db.pl',
        'Module/CoreList', 'Module/CoreList.pm', 'Unicode/Collate', 'Unicode/Collate.pm',
        'Pod/Perldoc', 'Pod/Perldoc.pm', 'Pod/Html', 'Pod/Html.pm', 'Pod/Man.pm',
        'Math', 'B', 'DBM_Filter', 'DBM_Filter.pm', 'Memoize', 'Memoize.pm', 'SelfLoader.pm',
        'unicore/TestNorm.pl', 'unicore/Name.pl', 'unicore/UCD.pl', 'unicore/lib/In',
        'unicore/To/NFKCCF.pl', 'unicore/To/NFKCSCF.pl', 'unicore/To/kEHDesc.pl'
      ];
      // Lowercase `pod/` holds 10 MB of Perl docs on case-sensitive Linux; never run on case-insensitive macOS (`Pod/` holds Pod::Usage!)
      if (process.platform === 'linux') {
        perlRemovals.push('pod');
      }
      for (const rel of perlRemovals) {
        await rm(join(verDir, rel), { recursive: true, force: true });
      }
      // Trim esoteric unicore property/script tables (keep Perl/Gc classes + case folding)
      const unicoreLib = join(verDir, 'unicore', 'lib');
      for (const entry of await readdir(unicoreLib, { withFileTypes: true }).catch(() => [])) {
        if (entry.isDirectory() && !keptPerlUnicoreLib.has(entry.name)) {
          await rm(join(unicoreLib, entry.name), { recursive: true, force: true });
        }
      }
      await removeMatchingFiles(join(verDir, 'unicore', 'To'), name =>
        !/^(?:Lower|Upper|Title|Fold|_Perl)/.test(name)
      );

      // Discover platform arch subdirectory dynamically (works on Linux x86_64 and macOS arm64/x64)
      for (const sub of await readdir(verDir, { withFileTypes: true }).catch(() => [])) {
        if (!sub.isDirectory()) continue;
        const archDir = join(verDir, sub.name);
        if (!(await access(join(archDir, 'Config.pm')).then(() => true, () => false))) continue;
        for (const rel of [
          'CORE', 'Devel', 'B', 'B.pm', 'Math', '.packlist',
          join('Unicode', 'Collate'), join('Unicode', 'Collate.pm'),
          'SDBM_File.pm', 'Opcode.pm',
          join('Time', 'Piece.pm'), join('Time', 'Seconds.pm'),
          join('IPC', 'SysV.pm'), join('IPC', 'Msg.pm'), join('IPC', 'Semaphore.pm'), join('IPC', 'SharedMem.pm'),
          join('auto', 'Unicode', 'Collate'), join('auto', 'B'), join('auto', 'Math'), join('auto', 'Devel'),
          join('auto', 're'), join('auto', 'SDBM_File'), join('auto', 'Opcode'),
          join('auto', 'Time', 'Piece'), join('auto', 'IPC', 'SysV'),
          join('auto', 'Compress', 'Raw', 'Bzip2'),
          join('auto', 'Encode', 'Byte'), join('Encode', 'Byte.pm'),
          join('auto', 'Encode', 'CN'), join('auto', 'Encode', 'JP'),
          join('auto', 'Encode', 'KR'), join('auto', 'Encode', 'TW'),
          join('auto', 'Encode', 'EBCDIC'), join('auto', 'Encode', 'Symbol'),
          join('Encode', 'CN'), join('Encode', 'JP'),
          join('Encode', 'KR'), join('Encode', 'TW'),
          join('Encode', 'EBCDIC'), join('Encode', 'Symbol')
        ]) {
          await rm(join(archDir, rel), { recursive: true, force: true });
        }
      }
      await removeMatchingFiles(verDir, name => name.endsWith('.pod'));
    }

    // Remove duplicate perl5.x binary copy and unused dev/pod scripts; strip perl + .so on Linux
    const perlBinDir = join(root, 'perl', 'bin');
    for (const entry of await readdir(perlBinDir).catch(() => [])) {
      if (/^(?:perl5\.|pod|perldoc|perlbug|perlthanks|h2|c2ph|pstruct|xsubpp|prove|ptar|instmodsh|json_pp|libnetcfg|enc|corelist|cpan|zipdetails|splain|shasum|streamzip|pl2pm)/.test(entry)) {
        await rm(join(perlBinDir, entry), { force: true });
      }
    }
    if (process.platform === 'linux') {
      try {
        await chmod(join(perlBinDir, 'perl'), 0o755);
        run('strip', ['--strip-unneeded', join(perlBinDir, 'perl')]);
      } catch { /* ignore strip errors */ }
      const soFiles = [];
      await removeMatchingFiles(join(root, 'perl', 'lib'), (name, full) => {
        if (name.endsWith('.so')) soFiles.push(full);
        return false;
      });
      for (const so of soFiles) {
        try {
          await chmod(so, 0o755);
          run('strip', ['--strip-unneeded', so]);
        } catch { /* ignore */ }
      }
    }
  }

  // Remove any dangling or circular symlinks left after package/binary pruning (required by macOS codesign --strict)
  if (!windows) {
    await removeBrokenSymlinks(root);
  }

  // Refresh kpathsea ls-R index after trimming
  try {
    run(join(bin, windows ? 'mktexlsr.exe' : 'mktexlsr'), [], { env });
  } catch { /* mktexlsr optional */ }
}

async function configureTex(root) {
  const windows = process.platform === 'win32';
  const bin = join(root, 'bin', texPlatform);
  const perlBin = windows ? join(root, 'tlpkg', 'tlperl', 'bin') : join(root, 'perl', 'bin');
  const pathKey = Object.keys(process.env).find(key => key.toLowerCase() === 'path') || 'PATH';
  const env = {
    ...process.env,
    [pathKey]: [bin, perlBin, process.env[pathKey]].filter(Boolean).join(delimiter),
    TEXMFHOME: join(root, 'texmf-home'),
    TEXMFCONFIG: join(root, 'texmf-config'),
    TEXMFVAR: join(root, 'texmf-var')
  };
  const selfUpdate = ['--repository', repository, 'update', '--self'];
  const install = ['--repository', repository, 'install', ...extraPackages];
  if (windows) {
    const perlExe = join(perlBin, 'perl.exe');
    const tlmgrScript = join(root, 'texmf-dist', 'scripts', 'texlive', 'tlmgr.pl');
    run(perlExe, [tlmgrScript, ...selfUpdate], { env });
    // On Windows, `tlmgr.pl update --self` stages the infrastructure tarballs and updater script
    // in `<root>/temp/updater-w32` for headless application outside the running tlmgr.pl process.
    const updater = join(root, 'temp', 'updater-w32');
    if (await access(updater).then(() => true, () => false)) {
      const script = await readFile(updater, 'utf8');
      const updateSection = script.split(/^:rollback\b/m)[0];
      const tarMatch = updateSection.match(/for %%I in \(([^)]+)\)/);
      const tlpMatch = updateSection.match(/_include_tlpobj\s+([^\r\n]+)/);
      if (!tarMatch || !tlpMatch) {
        throw new Error('Could not parse Windows tlmgr self-updater script');
      }
      const tars = tarMatch[1].trim().split(/\s+/);
      const tlpobjs = tlpMatch[1].trim().split(/\s+/);
      for (const tarName of tars) {
        run(join(root, 'temp', 'tar.exe'), ['-xmf', join('temp', tarName)], { cwd: root, env });
      }
      run(perlExe, [tlmgrScript, '_include_tlpobj', ...tlpobjs], { cwd: root, env });
      console.log('Applied Windows tlmgr self-update:', tars.join(', '), '->', tlpobjs.join(', '));
      await rm(join(root, 'temp'), { recursive: true, force: true });
    }
    run(perlExe, [tlmgrScript, ...install], { env });
  } else {
    const tlmgr = join(bin, 'tlmgr');
    run(tlmgr, selfUpdate, { env });
    run(tlmgr, install, { env });
  }
  await trimTexTree(root, env);
  for (const program of ['latexmk', 'pdflatex', 'xelatex', 'lualatex', 'bibtex', 'biber', 'synctex']) {
    await access(join(bin, program + (windows ? '.exe' : '')));
  }
}

export async function stageBundledTex() {
  if (!texPlatform) throw new Error('Bundled LaTeX is unavailable for ' + process.platform + ' ' + process.arch);
  const [tinytexVersion, variant, extension, digest] = tinytexArchives[process.platform];
  const name = 'TinyTeX-' + variant + '-v' + tinytexVersion + '.' + extension;
  const tinytexRelease = 'https://github.com/rstudio/tinytex-releases/releases/download/v' + tinytexVersion;
  const release = resolve('release');
  const downloads = join(release, 'bundled-tex-downloads');
  const linux = process.platform === 'linux';
  const inputs = [texPlatform, digest, perlHash, linux ? libcryptHash : null, repository, extraPackages, trimVersion];
  const buildId = createHash('sha256').update(JSON.stringify(inputs)).digest('hex').slice(0, 16);
  const cache = join(release, 'bundled-tex', buildId);
  const destination = join(cache, 'texlive');
  if (await access(join(destination, 'DRAFTROOM-TEX.md')).then(() => true, () => false)) return destination;

  // Reuse an existing pre-trim staged TinyTeX cache if available to avoid rebuilding Perl locally
  const legacyInputs = [texPlatform, digest, perlHash, linux ? libcryptHash : null, repository, extraPackages];
  const legacyId = createHash('sha256').update(JSON.stringify(legacyInputs)).digest('hex').slice(0, 16);
  const legacyDest = join(release, 'bundled-tex', legacyId, 'texlive');
  const hasLegacy = await access(join(legacyDest, 'DRAFTROOM-TEX.md')).then(() => true, () => false);

  await Promise.all([mkdir(cache, { recursive: true }), mkdir(downloads, { recursive: true })]);
  const scratch = await mkdtemp(join(cache, 'staging-'));
  try {
    const windows = process.platform === 'win32';
    let root;
    if (hasLegacy) {
      root = join(scratch, 'texlive');
      await cp(legacyDest, root, { recursive: true, verbatimSymlinks: true });
      const bin = join(root, 'bin', texPlatform);
      const perlBin = windows ? join(root, 'tlpkg', 'tlperl', 'bin') : join(root, 'perl', 'bin');
      const pathKey = Object.keys(process.env).find(key => key.toLowerCase() === 'path') || 'PATH';
      const env = {
        ...process.env,
        [pathKey]: [bin, perlBin, process.env[pathKey]].filter(Boolean).join(delimiter),
        TEXMFHOME: join(root, 'texmf-home'),
        TEXMFCONFIG: join(root, 'texmf-config'),
        TEXMFVAR: join(root, 'texmf-var')
      };
      await trimTexTree(root, env);
    } else {
      const archive = await download(downloads, name, tinytexRelease + '/' + name, digest);
      if (windows) {
        run(archive, ['-y', '-o' + scratch]);
      } else {
        run('tar', ['-xf', archive, '-C', scratch]);
      }
      root = join(scratch, linux ? '.TinyTeX' : 'TinyTeX');
      await access(join(root, 'LICENSE.TL'));
      if (!windows) await buildPerl(downloads, root);
      await configureTex(root);
    }
    await writeFile(join(root, 'DRAFTROOM-TEX.md'), [
      '# LaTeX for TeX Draftroom',
      '',
      'This is TinyTeX ' + tinytexVersion + ', based on TeX Live and packaged separately from the IDE.',
      'TeX Live is developed by TeX user groups. The package-specific notices and LICENSE.TL apply.',
      '',
      'Upstream TinyTeX archive: ' + tinytexRelease + '/' + name,
      'Upstream archive SHA-256: ' + digest,
      'TinyTeX project and license: https://github.com/rstudio/tinytex-releases',
      'TeX Live binary sources: https://github.com/TeX-Live/texlive-source',
      'TeX package sources: https://ctan.org/',
      '',
      'Added TeX Live packages: ' + extraPackages.join(', ') + '.',
      'Package repository: ' + repository,
      'The TeX Live package manager was updated before adding packages.',
      windows ? 'The Windows Perl runtime is supplied by TeX Live.' :
        'The Perl ' + perlVersion + ' license notices (Artistic and Copying) are in the perl directory. Upstream source: ' + perlSource + ' (SHA-256: ' + perlHash + ').',
      ...(linux ? ['The libxcrypt source archive and license notices are in the linux-compat directory.'] : []),
      ''
    ].join('\n'));
    await rename(root, destination);
    return destination;
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
}
