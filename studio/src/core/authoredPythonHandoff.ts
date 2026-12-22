import { validCompositionChildName } from './authoredCompositionManifest';
import { validLessonPngName } from './studioIllustratedLesson';

export const PYTHON_PREVIEW_STYLES = ['literary', 'minimal', 'marginal', 'stepmanual', 'registryfolio', 'versefolio'] as const;
export type PythonPreviewStyle = typeof PYTHON_PREVIEW_STYLES[number];

const flags = {
  bibliography: '--authored-bibliography', 'annal-record': '--annal-record', 'illustrated-lesson': '--illustrated-lesson', 'chapter-openers': '--inline-figure', composition: '--authored-composition', chat: '--authored-chat', epigraph: '--authored-epigraph',
  letter: '--authored-letter', procedure: '--authored-procedure', 'reference-table': '--reference-table',
  'self-check': '--authored-self-check', 'system-panel': '--authored-system-panel', sidenote: '--authored-sidenote', timeline: '--authored-timeline', verse: '--authored-verse',
} as const;
export type PythonPreviewMode = keyof typeof flags;

export function buildAuthoredPowerShell(sourceName: string, mode: PythonPreviewMode, style: PythonPreviewStyle,
  children: readonly string[] = []): string | null {
  if (!/^[\p{L}\p{M}\p{N} ._'()-]{1,195}\.[tT][xX][tT](?![\s\S])/u.test(sourceName) ||
      /^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(sourceName) || sourceName.trim() !== sourceName ||
      !Object.prototype.hasOwnProperty.call(flags, mode) || !PYTHON_PREVIEW_STYLES.includes(style)) return null;
  if (mode === 'composition' ? (children.length < 2 || children.length > 12 || children.some(name => !validCompositionChildName(name)) ||
      new Set(children.map(name => name.toLowerCase())).size !== children.length) : mode === 'illustrated-lesson' ?
      children.length !== 1 || !validLessonPngName(children[0]) : mode === 'chapter-openers' ?
      children.length < 1 || children.length > 8 || children.some(name => !validLessonPngName(name)) ||
      new Set(children.map(name => name.toLowerCase())).size !== children.length : children.length > 0) return null;
  const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
  const manifest = mode === 'composition' ? 'design.json' : mode + '.json';
  const inputs = [sourceName, manifest, ...children].map(local).join(', ');
  return [
    '& {',
    '  foreach ($abfInput in @(' + inputs + ')) {',
    "    if (-not (Test-Path -LiteralPath $abfInput -PathType Leaf)) { throw ('Missing input: ' + $abfInput) }",
    '  }',
    "  $abfOut = './abf-preview'",
    "  if (Test-Path -LiteralPath $abfOut) { throw 'Output folder already exists. Choose a new folder name.' }",
    '  $null = New-Item -ItemType Directory -Path $abfOut -ErrorAction Stop',
    '  autobookforge convert ' + local(sourceName) + ' ' + flags[mode] + ' ' + local(manifest) +
      ' --style ' + style + ' --format epub --no-vertical --correct-level 0 --no-llm --no-cover --font-embed none --ornament none --output $abfOut',
    '}',
  ].join('\n');
}
