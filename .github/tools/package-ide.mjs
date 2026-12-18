import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { access, mkdir, mkdtemp, readdir, readlink, rm, symlink } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { packageIde } from '../../ide/desktop/package.mjs';

const [platform, arch, variant] = process.argv.slice(2);
assert.equal(process.platform, platform);
assert.equal(process.arch, arch);
const cargoToml = readFileSync(resolve('Cargo.toml'), 'utf8');
const version = cargoToml.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
assert(version, 'Version missing from ide/Cargo.toml');

async function verifyApp(location) {
  let resources = join(location, 'resources');
  let executable = join(location, platform === 'win32' ? 'tex-draftroom.exe' : 'tex-draftroom');
  if (platform === 'darwin') {
    const appName = (await readdir(location)).find(name => name.endsWith('.app'));
    assert(appName, 'macOS app bundle missing');
    const macApp = join(location, appName);
    const contents = join(macApp, 'Contents');
    const plist = join(contents, 'Info.plist');
    execFileSync('codesign', ['--verify', '--deep', '--strict', '--verbose=2', macApp], { stdio: 'inherit' });
    const readPlist = key => execFileSync('plutil', ['-extract', key, 'raw', plist], { encoding: 'utf8' }).trim();
    const binaryName = readPlist('CFBundleExecutable');
    executable = join(contents, 'MacOS', binaryName);
    resources = join(contents, 'Resources');
    const icon = readPlist('CFBundleIconFile');
    assert.deepEqual(readFileSync(join(resources, icon.endsWith('.icns') ? icon : icon + '.icns')),
      readFileSync('assets/tex-draftroom.icns'));
  }
  const reported = execFileSync(executable, ['--version'], { encoding: 'utf8', timeout: 20_000 }).trim();
  assert(reported.includes(version), 'Unexpected version output: ' + reported);
  execFileSync(executable, ['--verify-bundled-tex', join(resources, 'texlive')], { stdio: 'inherit' });
  return executable;
}

function script(file) {
  return fileURLToPath(new URL('./installers/' + file, import.meta.url));
}

function run(command, args, options) {
  execFileSync(command, args, { stdio: 'inherit', ...options });
}

function verifyFirstLaunch(executable) {
  run(executable, ['--smoke-test', resolve('release', 'first-launch-' + variant)]);
}

async function packageWindows(location, output) {
  const programs = process.env['ProgramFiles(x86)'] || process.env.ProgramFiles;
  const makensis = join(programs, 'NSIS', 'makensis.exe');
  run(makensis, ['/V2', '/DAPP_DIR=' + location, '/DOUTPUT=' + output,
    '/DVERSION=' + version, '/DAPP_ICON=' + resolve('assets/tex-draftroom.ico'), script('windows.nsi')]);

  const temp = await mkdtemp(join(tmpdir(), 'draftroom-install-'));
  try {
    run(output, ['/S', '/D=' + temp], {
      argv0: '"' + output + '"', windowsVerbatimArguments: true, timeout: 300_000
    });
    const installed = await verifyApp(join(temp, 'app'));
    verifyFirstLaunch(installed);
    const uninstaller = join(temp, 'Uninstall.exe');
    run(uninstaller, ['/S', '_?=' + temp], {
      argv0: '"' + uninstaller + '"', windowsVerbatimArguments: true, timeout: 120_000
    });
    await assert.rejects(access(join(temp, 'app')), { code: 'ENOENT' });
  } finally {
    await rm(temp, { recursive: true, force: true, maxRetries: 4 });
  }
}

async function packageMac(location, output) {
  const temp = await mkdtemp(join(tmpdir(), 'draftroom-dmg-'));
  const source = join(temp, 'image');
  const mount = join(temp, 'mount');
  await mkdir(source);
  await mkdir(mount);
  try {
    const app = (await readdir(location)).find(name => name.endsWith('.app'));
    assert(app, 'macOS app bundle missing');
    run('ditto', [join(location, app), join(source, app)]);
    await symlink('/Applications', join(source, 'Applications'));
    run('hdiutil', ['create', '-ov', '-srcfolder', source, '-volname', 'TeX Draftroom',
      '-fs', 'HFS+', '-format', 'UDZO', output]);
    run('hdiutil', ['verify', output]);
    run('hdiutil', ['attach', '-readonly', '-nobrowse', '-mountpoint', mount, output]);
    try {
      assert.equal(await readlink(join(mount, 'Applications')), '/Applications');
      const installed = join(temp, 'Applications');
      await mkdir(installed);
      run('ditto', [join(mount, app), join(installed, app)]);
      verifyFirstLaunch(await verifyApp(installed));
    } finally {
      run('hdiutil', ['detach', mount]);
    }
  } finally {
    await rm(temp, { recursive: true, force: true });
  }
}

const [bundle] = await packageIde(platform, arch);
const location = resolve(bundle);
const output = resolve('release');
const stem = join(output, 'tex-draftroom-ide-' + version + '-' + variant);
if (platform === 'linux') {
  await verifyApp(location);
  run('bash', [script('linux.sh'), location, output, version]);
  run('bash', [script('check-linux.sh'), output, version]);
} else if (platform === 'win32') {
  await packageWindows(location, stem + '-setup.exe');
} else {
  await packageMac(location, stem + '.dmg');
}
console.log('Verified installer output for ' + basename(stem));
