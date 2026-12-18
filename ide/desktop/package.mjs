import { execFileSync, spawnSync } from 'node:child_process';
import { copyFile, cp, mkdir, open, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { stageBundledTex } from './stage-tex.mjs';

async function readCargoVersion() {
  const toml = await readFile(fileURLToPath(new URL('../Cargo.toml', import.meta.url)), 'utf8');
  const match = toml.match(/^version\s*=\s*"([^"]+)"/m);
  if (!match) throw new Error('Could not read version from ide/Cargo.toml');
  return match[1];
}

async function sealMacBundle(app, texlive) {
  const runtime = join(app, 'Contents', 'Resources', 'texlive');
  await cp(texlive, runtime, { recursive: true, verbatimSymlinks: true });
  const machO = new Set([0xfeedface, 0xcefaedfe, 0xfeedfacf, 0xcffaedfe, 0xcafebabe, 0xbebafeca, 0xcafebabf, 0xbfbafeca]);
  const unsigned = [];
  const header = Buffer.alloc(4);
  for (const directory of ['bin', 'perl', 'tlpkg/installer']) {
    for (const entry of await readdir(join(runtime, directory), { withFileTypes: true, recursive: true }).catch(() => [])) {
      if (!entry.isFile()) continue;
      const file = join(entry.parentPath, entry.name);
      const reader = await open(file, 'r');
      let bytesRead;
      try {
        ({ bytesRead } = await reader.read(header));
      } finally {
        await reader.close();
      }
      if (bytesRead !== 4 || !machO.has(header.readUInt32BE())) continue;
      const signature = spawnSync('codesign', ['--verify', '--strict', file], { stdio: 'ignore' });
      if (signature.error) throw signature.error;
      if (signature.status !== 0) unsigned.push(file);
    }
  }
  if (unsigned.length) {
    execFileSync('codesign', ['--force', '--sign', '-', '--timestamp=none', ...unsigned], { stdio: 'inherit' });
  }
  execFileSync('codesign', [
    '--force', '--sign', '-', '--timestamp=none', app
  ], { stdio: 'inherit' });
}

export async function packageIde(platform = process.platform, arch = process.arch) {
  if (platform !== process.platform || arch !== process.arch) {
    throw new Error('Build the bundled app on a native ' + platform + ' ' + arch + ' runner.');
  }
  const version = await readCargoVersion();
  // Build optimized native Rust release binary
  execFileSync('cargo', ['build', '--release'], { stdio: 'inherit' });

  const texlive = await stageBundledTex();
  const exeName = platform === 'win32' ? 'tex-draftroom.exe' : 'tex-draftroom';
  const builtBinary = resolve('target', 'release', exeName);
  const license = fileURLToPath(new URL('../../LICENSE', import.meta.url));
  const iconBase = fileURLToPath(new URL('../assets/tex-draftroom', import.meta.url));
  const outDir = resolve('release', 'TeX Draftroom-' + platform + '-' + arch);

  await rm(outDir, { recursive: true, force: true });
  await mkdir(outDir, { recursive: true });

  if (platform === 'darwin') {
    const app = join(outDir, 'TeX Draftroom.app');
    const contents = join(app, 'Contents');
    const macos = join(contents, 'MacOS');
    const resources = join(contents, 'Resources');
    await Promise.all([mkdir(macos, { recursive: true }), mkdir(resources, { recursive: true })]);
    await copyFile(builtBinary, join(macos, 'tex-draftroom'));
    await copyFile(iconBase + '.icns', join(resources, 'tex-draftroom.icns'));
    await copyFile(license, join(resources, 'LICENSE'));
    await writeFile(join(contents, 'Info.plist'), `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>TeX Draftroom</string>
  <key>CFBundleDisplayName</key><string>TeX Draftroom</string>
  <key>CFBundleIdentifier</key><string>org.texdraftroom.ide</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleExecutable</key><string>tex-draftroom</string>
  <key>CFBundleIconFile</key><string>tex-draftroom.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
`);
    await sealMacBundle(app, texlive);
  } else {
    const resources = join(outDir, 'resources');
    await mkdir(resources, { recursive: true });
    await copyFile(builtBinary, join(outDir, exeName));
    await copyFile(license, join(outDir, 'LICENSE'));
    await copyFile(license, join(resources, 'LICENSE'));
    if (platform === 'linux') {
      await copyFile(iconBase + '.png', join(resources, 'tex-draftroom.png'));
    }
    await cp(texlive, join(resources, 'texlive'), { recursive: true, verbatimSymlinks: true });
  }
  return [outDir];
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  console.log((await packageIde(...process.argv.slice(2))).join('\n'));
}
