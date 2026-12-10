import { packager } from '@electron/packager';
import { cp } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import manifest from '../package.json' with { type: 'json' };
import { stageBundledTex } from './stage-tex.mjs';

export async function packageIde(platform = process.platform, arch = process.arch) {
  if (platform !== process.platform || arch !== process.arch) {
    throw new Error('Build the bundled app on a native ' + platform + ' ' + arch + ' runner.');
  }
  const texlive = await stageBundledTex();
  return packager({
    dir: '.',
    out: 'release',
    platform,
    arch,
    overwrite: true,
    executableName: 'tex-draftroom',
    extraResource: [fileURLToPath(new URL('../../LICENSE', import.meta.url))],
    afterCopyExtraResources: [({ buildPath }) => {
      const resources = platform === 'darwin'
        ? join(buildPath, manifest.productName + '.app', 'Contents', 'Resources')
        : join(buildPath, 'resources');
      return cp(texlive, join(resources, 'texlive'), { recursive: true, verbatimSymlinks: true });
    }],
    asar: true,
    ...(platform === 'darwin' && {
      osxSign: {
        identity: '-', identityValidation: false, preAutoEntitlements: false, continueOnError: false
      }
    }),
    ignore: [
      /^\/(node_modules|release|test|src|\.taste-skill)(\/|$)/,
      /^\/pnpm-(lock\.yaml|workspace\.yaml)$/,
      /^\/(index\.html|vite\.config\.js|desktop\/(?:package|stage-tex)\.mjs)$/
    ]
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  console.log((await packageIde(...process.argv.slice(2))).join('\n'));
}
