import { packager } from '@electron/packager';
import { execFileSync, spawnSync } from 'node:child_process';
import { cp, open, readdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import manifest from '../package.json' with { type: 'json' };
import { stageBundledTex } from './stage-tex.mjs';

async function sealMacBundle(app, texlive) {
  const runtime = join(app, 'Contents', 'Resources', 'texlive');
  await cp(texlive, runtime, { recursive: true, verbatimSymlinks: true });
  // Seal TeX data as app resources and sign only native code within the toolchain.
  const machO = new Set([0xfeedface, 0xcefaedfe, 0xfeedfacf, 0xcffaedfe, 0xcafebabe, 0xbebafeca, 0xcafebabf, 0xbfbafeca]);
  const unsigned = [];
  const header = Buffer.alloc(4);
  for (const directory of ['bin', 'perl', 'tlpkg/installer']) {
    for (const entry of await readdir(join(runtime, directory), { withFileTypes: true, recursive: true })) {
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
    '--force', '--sign', '-', '--timestamp=none',
    '--preserve-metadata=identifier,entitlements,requirements,flags', app
  ], { stdio: 'inherit' });
}

export async function packageIde(platform = process.platform, arch = process.arch) {
  if (platform !== process.platform || arch !== process.arch) {
    throw new Error('Build the bundled app on a native ' + platform + ' ' + arch + ' runner.');
  }
  const texlive = await stageBundledTex();
  const icon = fileURLToPath(new URL('../assets/tex-draftroom', import.meta.url));
  const locations = await packager({
    dir: '.',
    out: 'release',
    platform,
    arch,
    overwrite: true,
    executableName: 'tex-draftroom',
    icon,
    extraResource: [fileURLToPath(new URL('../../LICENSE', import.meta.url)),
      ...(platform === 'linux' ? [icon + '.png'] : [])],
    afterCopyExtraResources: platform === 'darwin' ? [] : [({ buildPath }) =>
      cp(texlive, join(buildPath, 'resources', 'texlive'), { recursive: true, verbatimSymlinks: true })
    ],
    asar: true,
    ...(platform === 'darwin' && {
      osxSign: {
        identity: '-', identityValidation: false, preAutoEntitlements: false, continueOnError: false
      }
    }),
    ignore: [
      /^\/(node_modules|release|test|examples|src|\.taste-skill)(\/|$)/,
      /^\/assets\/tex-draftroom\.(ico|icns)$/,
      /^\/pnpm-(lock\.yaml|workspace\.yaml)$/,
      /^\/(index\.html|vite\.config\.js|desktop\/(?:package|stage-tex)\.mjs)$/
    ]
  });
  if (platform === 'darwin') {
    await sealMacBundle(join(locations[0], manifest.productName + '.app'), texlive);
  }
  return locations;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  console.log((await packageIde(...process.argv.slice(2))).join('\n'));
}
