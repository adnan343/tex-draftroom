import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { access, copyFile, cp, mkdir, mkdtemp, rename, rm, writeFile } from 'node:fs/promises';
import { availableParallelism, tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { texPlatform } from './workspace.mjs';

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
    await copyFile(archive, join(destination, 'perl', perlName));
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
  const install = ['--repository', repository, 'install', '--with-src', '--with-doc', ...extraPackages];
  if (windows) {
    run(join(perlBin, 'perl.exe'), [join(root, 'texmf-dist', 'scripts', 'texlive', 'tlmgr.pl'), ...install], { env });
  } else {
    const tlmgr = join(bin, 'tlmgr');
    if (process.platform === 'darwin') {
      run(tlmgr, ['--repository', repository, 'update', '--self'], { env });
    }
    run(tlmgr, install, { env });
  }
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
  const inputs = [texPlatform, digest, perlHash, linux ? libcryptHash : null, repository, extraPackages];
  const buildId = createHash('sha256').update(JSON.stringify(inputs)).digest('hex').slice(0, 16);
  const cache = join(release, 'bundled-tex', buildId);
  const destination = join(cache, 'texlive');
  if (await access(join(destination, 'DRAFTROOM-TEX.md')).then(() => true, () => false)) return destination;
  await Promise.all([mkdir(cache, { recursive: true }), mkdir(downloads, { recursive: true })]);
  const archive = await download(downloads, name, tinytexRelease + '/' + name, digest);
  const scratch = await mkdtemp(join(cache, 'staging-'));
  try {
    const windows = process.platform === 'win32';
    if (windows) {
      run(archive, ['-y', '-o' + scratch]);
    } else {
      run('tar', ['-xf', archive, '-C', scratch]);
    }
    const root = join(scratch, linux ? '.TinyTeX' : 'TinyTeX');
    await access(join(root, 'LICENSE.TL'));
    if (!windows) await buildPerl(downloads, root);
    await configureTex(root);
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
      ...(process.platform === 'darwin' ? ['The TeX Live package manager was updated before adding packages.'] : []),
      windows ? 'The Windows Perl runtime is supplied by TeX Live.' :
        'The Perl ' + perlVersion + ' source archive and its license notices are in the perl directory.',
      ...(linux ? ['The libxcrypt source archive and license notices are in the linux-compat directory.'] : []),
      ''
    ].join('\n'));
    await rename(root, destination);
    return destination;
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
}
