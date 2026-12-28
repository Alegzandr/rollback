// Makes the folder of the interface, ready to be copied next to the engine as `ui`:
//   npm run package [-- PLATFORM]
// The result is out/interface, with Rollback-UI.exe inside. The platform is win32 by default.

import { flipFuses, FuseV1Options, FuseVersion } from '@electron/fuses';
import { packager } from '@electron/packager';
import { existsSync, readFileSync } from 'node:fs';
import { cp, readdir, rm } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const out = path.join(root, 'out', 'interface');
const platform = process.argv[2] ?? 'win32';

const LANGUAGES = new Set(['en-US.pak', 'fr.pak']);
/** WebGPU, which this page never uses. Absent from some versions of Electron. */
const UNUSED = ['dxcompiler.dll', 'dxil.dll'];

// One version for the whole application.
const version = /^version = "(.+)"/m.exec(readFileSync(path.join(root, '..', 'engine', 'Cargo.toml'), 'utf8'))[1];

const [folder] = await packager({
  dir: root,
  out: path.join(root, 'out', 'packager'),
  overwrite: true,
  quiet: true,
  platform,
  arch: 'x64',
  name: 'Rollback-UI',
  appVersion: version,
  icon: path.join(root, '..', 'brand', 'logo', 'rollback.ico'),
  win32metadata: { CompanyName: 'Rollback', FileDescription: 'Rollback', ProductName: 'Rollback' },
  asar: true,
  // Everything is already in the bundles.
  prune: false,
  ignore: (file) => file !== '' && !/^\/(package\.json$|dist($|\/))/.test(file),
});

for (const file of await readdir(path.join(folder, 'locales'))) {
  if (!LANGUAGES.has(file)) await rm(path.join(folder, 'locales', file));
}
for (const file of UNUSED) await rm(path.join(folder, file), { force: true });

const program = path.join(folder, platform === 'win32' ? 'Rollback-UI.exe' : 'Rollback-UI');
if (!existsSync(program)) throw new Error(`${program} was not made`);
// This program only runs its own page, and nothing can turn it into something else.
await flipFuses(program, {
  version: FuseVersion.V1,
  [FuseV1Options.RunAsNode]: false,
  [FuseV1Options.EnableNodeOptionsEnvironmentVariable]: false,
  [FuseV1Options.EnableNodeCliInspectArguments]: false,
  [FuseV1Options.EnableEmbeddedAsarIntegrityValidation]: platform === 'win32',
  [FuseV1Options.OnlyLoadAppFromAsar]: true,
  [FuseV1Options.GrantFileProtocolExtraPrivileges]: false,
});

await rm(out, { recursive: true, force: true });
await cp(folder, out, { recursive: true });
await rm(path.join(root, 'out', 'packager'), { recursive: true });
console.log(`${path.relative(process.cwd(), out)} is ready, version ${version}`);
