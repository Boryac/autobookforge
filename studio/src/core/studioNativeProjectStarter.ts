export const PROJECT_STARTER_PRESETS = { novel: 'literary', reference: 'business', classics: 'classic' } as const;
export type ProjectStarterCategory = keyof typeof PROJECT_STARTER_PRESETS;
export type ProjectStarterFields = { directory: string; source: string; title: string; category: string };
const bytes = new TextEncoder();
const controls = /[\p{Cc}\p{Cs}\u2028\u2029\ufeff]/u;
// PowerShell interprets smart quotes as quotes. Windows legacy native
// argument passing can also change embedded ASCII double quotes.
const ambiguousShellQuote = /["\u2018-\u201f]/u;
const devices = /^(?:CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[0-9¹²³])$/i;
function portableSegment(value: string) {
  return !!value && value.trim() === value && !value.endsWith('.') &&
    !/[<>:"\\|?*]/.test(value) && !controls.test(value) &&
    !ambiguousShellQuote.test(value) && !devices.test(value.split('.')[0].trimEnd());
}
export const projectPowerShellLiteral = (arg: string) => "'" + arg.replace(/'/g, "''") + "'";

export function localProjectDirectory(directory: string): string | null {
  if (!/^[A-Za-z]:[\\/]/.test(directory) || directory.length > 1024 || directory.trim() !== directory ||
      /^..[\\/][\\/]/.test(directory)) return null;
  const segments = directory.slice(3).replace(/[\\/]$/, '').split(/[\\/]/);
  if (segments[0] !== '' ? !segments.every(portableSegment) : directory.length !== 3) return null;
  return directory.slice(0, 2) + '/' + segments.join('/');
}

export function prepareNativeProjectStarter(input: ProjectStarterFields) {
  const { directory, source, title, category } = input;
  const disk = localProjectDirectory(directory);
  if (!disk || !source.length || bytes.encode(source).byteLength > 1024 || !source.split('/').every(portableSegment) ||
      !/\.(?:txt|text|md|markdown)$/iu.test(source) || /(?:^|\/)\.(?:txt|text|md|markdown)$/iu.test(source) ||
      !title.trim().length || bytes.encode(title).byteLength > 320 || controls.test(title) || ambiguousShellQuote.test(title) ||
      !Object.prototype.hasOwnProperty.call(PROJECT_STARTER_PRESETS, category)) return null;
  const destination = disk.replace(/\/$/, '') + '/Bookfile.toml';
  const preset = PROJECT_STARTER_PRESETS[category as ProjectStarterCategory];
  const command = '& abf-project-init ' + [disk, category, title, source].map(projectPowerShellLiteral).join(' ');
  return { command, destination, preset, source, title };
}
