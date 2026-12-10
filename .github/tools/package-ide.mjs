import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { readdir } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { basename, dirname, join, normalize, resolve } from 'node:path';

const [platform, arch, variant] = process.argv.slice(2);
assert.equal(process.platform, platform);
assert.equal(process.arch, arch);
const require = createRequire(resolve('package.json'));
const { packager } = require('@electron/packager');
const { extractFile, listPackage } = createRequire(require.resolve('@electron/packager'))('@electron/asar');
const { version, devDependencies } = require('./package.json');
assert.equal(version, '0.1.2');

const options = {
  dir: '.', out: 'release', platform, arch, executableName: 'tex-draftroom',
  extraResource: [resolve('../LICENSE')], asar: true,
  ignore: [
    /^\/(node_modules|release|test|src|\.taste-skill)(\/|$)/,
    /^\/pnpm-(lock\.yaml|workspace\.yaml)$/,
    /^\/(index\.html|vite\.config\.js|desktop\/package\.mjs)$/
  ]
};
if (platform === 'darwin') {
  options.osxSign = {
    identity: '-', identityValidation: false, preAutoEntitlements: false, continueOnError: false
  };
}
const [bundle] = await packager(options);
const location = resolve(bundle);
let resources = join(location, 'resources');
let executable = join(location, platform === 'win32' ? 'tex-draftroom.exe' : 'tex-draftroom');
let macApp;
if (platform === 'darwin') {
  const appName = (await readdir(location)).find(name => name.endsWith('.app'));
  assert(appName, 'macOS app bundle missing');
  macApp = join(location, appName);
  const contents = join(macApp, 'Contents');
  const plist = join(contents, 'Info.plist');
  execFileSync('codesign', ['--verify', '--deep', '--strict', '--verbose=2', macApp], { stdio: 'inherit' });
  const binaryName = execFileSync('plutil', ['-extract', 'CFBundleExecutable', 'raw', plist], { encoding: 'utf8' }).trim();
  executable = join(contents, 'MacOS', binaryName);
  resources = join(contents, 'Resources');
}
const runtime = execFileSync(executable, ['-p', 'JSON.stringify([process.platform,process.arch,process.versions.electron])'], {
  env: { ...process.env, ELECTRON_RUN_AS_NODE: '1' }, encoding: 'utf8', timeout: 20_000
});
assert.deepEqual(JSON.parse(runtime), [platform, arch, devDependencies.electron]);

const asar = join(resources, 'app.asar');
const readPackaged = file => extractFile(asar, normalize(file));
assert.equal(JSON.parse(readPackaged('package.json')).version, version);
for (const file of ['desktop/workspace.mjs', 'desktop/main.mjs', 'desktop/preload.cjs', 'dist/index.html']) {
  assert.deepEqual(readPackaged(file), readFileSync(file), file);
}
const renderer = readPackaged('dist/index.html').toString();
assert(!renderer.includes('/src/app.js'));
for (const entry of renderer.matchAll(/(?:src|href)="\.\/(assets\/[^"]+)"/g)) {
  assert.deepEqual(readPackaged('dist/' + entry[1]), readFileSync('dist/' + entry[1]));
}
assert(listPackage(asar).some(file => /dist[\\/]assets[\\/]pdf\.worker-.*\.mjs$/.test(file)));

const stem = 'tex-draftroom-ide-' + version + '-' + variant;
const archive = resolve('release', stem + (platform === 'linux' ? '.tar.gz' : '.zip'));
if (platform === 'darwin') {
  execFileSync('ditto', ['-c', '-k', '--sequesterRsrc', '--keepParent', macApp, archive], { stdio: 'inherit' });
  execFileSync('unzip', ['-tq', archive], { stdio: 'inherit' });
} else {
  const tar = platform === 'win32' ? join(process.env.SystemRoot, 'System32', 'tar.exe') : 'tar';
  const mode = platform === 'linux' ? '-czf' : '-acf';
  execFileSync(tar, [mode, basename(archive), basename(location)], { cwd: dirname(location), stdio: 'inherit' });
  assert(execFileSync(tar, ['-tf', archive], { encoding: 'utf8' }).includes('/resources/app.asar'));
}
console.log('Verified ' + basename(archive) + ' with Electron ' + runtime.trim());
