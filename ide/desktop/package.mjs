import { packager } from '@electron/packager';
import { fileURLToPath } from 'node:url';

const [platform = process.platform, arch = process.arch] = process.argv.slice(2);
const locations = await packager({
  dir: '.',
  out: 'release',
  platform,
  arch,
  overwrite: true,
  executableName: 'tex-draftroom',
  extraResource: [fileURLToPath(new URL('../../LICENSE', import.meta.url))],
  asar: true,
  ignore: [
    /^\/(node_modules|release|test|src|\.taste-skill)(\/|$)/,
    /^\/pnpm-(lock\.yaml|workspace\.yaml)$/,
    /^\/(index\.html|vite\.config\.js|desktop\/package\.mjs)$/
  ]
});
console.log(locations.join('\n'));
