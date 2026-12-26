// The Mac side of build.mjs: Infinigram.app, signed ad hoc, and its disk image. Needs a Mac, apart from infoPlist.
import { execFileSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import path from 'node:path';

/** The oldest macOS it runs on: the first for Apple's chips. */
export const OLDEST = '11.0';

const escape = (s) => s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
const xml = (value, indent = '') => {
  const inner = indent + '  ';
  if (value === true || value === false) return `<${value}/>`;
  if (typeof value === 'string') return `<string>${escape(value)}</string>`;
  if (Array.isArray(value)) return `<array>\n${value.map((v) => inner + xml(v, inner)).join('\n')}\n${indent}</array>`;
  const entries = Object.entries(value).map(([k, v]) => `${inner}<key>${escape(k)}</key>\n${inner}${xml(v, inner)}`);
  return `<dict>\n${entries.join('\n')}\n${indent}</dict>`;
};

/**
 * The bundle's Info.plist. There is no LSFileQuarantineEnabled: it would make Gatekeeper stop the next update.
 */
export function infoPlist({ name, bundle, release }, version) {
  const info = {
    CFBundleDevelopmentRegion: 'en',
    CFBundleDisplayName: name,
    CFBundleExecutable: name,
    CFBundleIconFile: 'icon.icns',
    CFBundleIdentifier: bundle,
    CFBundleInfoDictionaryVersion: '6.0',
    CFBundleName: name,
    CFBundlePackageType: 'APPL',
    CFBundleShortVersionString: version,
    CFBundleVersion: version,
    CFBundleDocumentTypes: [
      {
        CFBundleTypeExtensions: ['izd'],
        CFBundleTypeIconFile: 'icon.icns',
        CFBundleTypeName: 'Infinigram diagram',
        CFBundleTypeRole: 'Editor',
        // A preview only offers itself under "Open With".
        LSHandlerRank: release ? 'Default' : 'Alternate',
      },
    ],
    LSApplicationCategoryType: 'public.app-category.developer-tools',
    LSMinimumSystemVersion: OLDEST,
    NSHighResolutionCapable: true,
    NSPrincipalClass: 'NSApplication',
    NSSupportsAutomaticGraphicsSwitching: true,
  };
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
${xml(info)}
</plist>
`;
}

const run = (command, args) => execFileSync(command, args, { stdio: ['ignore', 'inherit', 'inherit'] });

/** An .icns of all the sizes, made from one large picture. */
function icns(png, work, to) {
  const set = path.join(work, 'icon.iconset');
  mkdirSync(set, { recursive: true });
  for (const size of [16, 32, 128, 256, 512])
    for (const [scale, tail] of [
      [1, ''],
      [2, '@2x'],
    ]) {
      const side = String(size * scale);
      run('sips', ['-z', side, side, png, '--out', path.join(set, `icon_${size}x${size}${tail}.png`)]);
    }
  run('iconutil', ['-c', 'icns', set, '-o', to]);
}

/**
 * Makes `<name>.app` in `work` from the programs built for each kind of Mac, and the disk image `dmg` that holds it and
 * a link to Applications. Returns the app's path.
 */
export function makeMac({ kind, version, programs, files, icon, work, dmg }) {
  rmSync(work, { recursive: true, force: true });
  const image = path.join(work, 'image'),
    app = path.join(image, `${kind.name}.app`),
    contents = path.join(app, 'Contents'),
    program = path.join(contents, 'MacOS', kind.name),
    resources = path.join(contents, 'Resources');
  mkdirSync(path.dirname(program), { recursive: true });
  mkdirSync(resources, { recursive: true });
  run('lipo', ['-create', '-output', program, ...programs]);
  chmodSync(program, 0o755);
  writeFileSync(path.join(contents, 'Info.plist'), infoPlist(kind, version));
  writeFileSync(path.join(contents, 'PkgInfo'), 'APPL????');
  for (const file of files) copyFileSync(file, path.join(resources, path.basename(file)));
  icns(icon, work, path.join(resources, 'icon.icns'));
  // Ad hoc: there is no paid certificate yet. It has to cover the whole bundle, or an update is refused.
  run('codesign', ['--force', '--deep', '--sign', '-', app]);
  run('codesign', ['--verify', '--deep', '--strict', app]);
  symlinkSync('/Applications', path.join(image, 'Applications'));
  const make = () =>
    run(
      'hdiutil',
      ['create', '-volname', `${kind.name} ${version}`, '-srcfolder', image, '-ov'].concat([
        '-fs',
        'HFS+',
        '-format',
        'UDZO',
        dmg,
      ]),
    );
  // On GitHub's Macs this now and then finds the disk busy.
  for (let i = 1; ; i++) {
    try {
      make();
      break;
    } catch (e) {
      if (i >= 5) throw e;
      execFileSync('sleep', ['5']);
    }
  }
  return app;
}
