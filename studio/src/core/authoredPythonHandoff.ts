import { SELF_CHECK_STYLES, type SelfCheckStyle } from './authoredSelfCheckManifest';
import { LETTER_STYLES, type LetterStyle } from './authoredLetterManifest';
import { PROCEDURE_STYLES, type ProcedureStyle } from './authoredProcedureManifest';
import { EXERCISE_EDITIONS, type ExerciseEdition } from './studioExerciseEdition';
import { PARALLEL_STYLES, type ParallelStyle } from './studioParallelText';
import { validCompositionChildName } from './authoredCompositionManifest';
import { validLessonPngName } from './studioIllustratedLesson';
import { PUBLIC_HISTORY_STYLES, type PublicHistoryStyle } from './studioPublicEditionHistory';
import { CODE_EXAMPLE_STYLES, type CodeExampleStyle } from './authoredCodeExampleManifest';
import { RESEARCH_FOLIO_STYLES, type ResearchFolioStyle } from './authoredResearchFolioManifest';
import { MAP_PLATE_STYLES, type MapPlateStyle } from './authoredMapPlateManifest';
import { CASTFOLIO_STYLES, type CastfolioStyle } from './authoredCastfolioManifest';
import { WITNESS_STYLES, type WitnessStyle } from './authoredWitnessManifest';

export const PYTHON_PREVIEW_STYLES = ['literary', 'minimal', 'marginal', 'stepmanual', 'registryfolio', 'versefolio'] as const;
export type PythonPreviewStyle = typeof PYTHON_PREVIEW_STYLES[number];
export const FIGURE_COLLECTION_STYLES = [...PYTHON_PREVIEW_STYLES, 'atlasfolio'] as const;
export type FigureCollectionStyle = typeof FIGURE_COLLECTION_STYLES[number];

const flags = {
  bibliography: '--authored-bibliography', 'annal-record': '--annal-record', 'illustrated-lesson': '--illustrated-lesson', 'chapter-openers': '--inline-figure', composition: '--authored-composition', chat: '--authored-chat', epigraph: '--authored-epigraph',
  letter: '--authored-letter', procedure: '--authored-procedure', 'reference-table': '--reference-table',
  'self-check': '--authored-self-check', 'system-panel': '--authored-system-panel', sidenote: '--authored-sidenote', timeline: '--authored-timeline', verse: '--authored-verse',
} as const;
export type PythonPreviewMode = keyof typeof flags;

function validSourceName(sourceName: string) {
  return /^[\p{L}\p{M}\p{N} ._'()-]{1,195}\.[tT][xX][tT](?![\s\S])/u.test(sourceName) &&
    !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(sourceName) && sourceName.trim() === sourceName;
}
const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";

export function buildAuthoredPowerShell(sourceName: string, mode: PythonPreviewMode, style: PythonPreviewStyle,
  children: readonly string[] = []): string | null {
  if (!validSourceName(sourceName) ||
      !Object.prototype.hasOwnProperty.call(flags, mode) || !PYTHON_PREVIEW_STYLES.includes(style)) return null;
  if (mode === 'composition' ? (children.length < 2 || children.length > 12 || children.some(name => !validCompositionChildName(name)) ||
      new Set(children.map(name => name.toLowerCase())).size !== children.length) : mode === 'illustrated-lesson' ?
      children.length !== 1 || !validLessonPngName(children[0]) : mode === 'chapter-openers' ?
      children.length < 1 || children.length > 8 || children.some(name => !validLessonPngName(name)) ||
      new Set(children.map(name => name.toLowerCase())).size !== children.length : children.length > 0) return null;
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

export function buildAnnotatedVersePowerShell(sourceName: string, sourceSha: string): string | null {
  return buildPinnedPreview(sourceName, sourceSha, ['./verse.json', './scholarly-note.json'], 'annotatedverse',
    "--authored-verse './verse.json' --scholarly-note './scholarly-note.json'");
}

export function buildPromptbookPowerShell(sourceName: string, sourceSha: string): string | null {
  return buildPinnedPreview(sourceName, sourceSha, ['./script.json'], 'promptbook', "--dramatic-script './script.json'");
}

export function buildParallelTextPowerShell(sourceName: string, sourceSha: string, style: ParallelStyle): string | null {
  return PARALLEL_STYLES.includes(style) ?
    buildPinnedPreview(sourceName, sourceSha, ['./parallel.json'], style, "--parallel-text './parallel.json'") : null;
}

export function buildInlineFigurePowerShell(sourceName: string, sourceSha: string, pngName: string, pngSha: string): string | null {
  if (!validLessonPngName(pngName) || pngSha.length !== 64 || !/^[0-9a-f]+$/.test(pngSha)) return null;
  return buildPinnedPreview(sourceName, sourceSha, ['./inline-figure.json', './' + pngName], 'literary',
    "--inline-figure './inline-figure.json'", [{ name: pngName, sha: pngSha }], 'inline-figure');
}

export function buildProcedurePowerShell(sourceName: string, sourceSha: string, style: ProcedureStyle): string | null {
  return PROCEDURE_STYLES.includes(style) ?
    buildPinnedPreview(sourceName, sourceSha, ['./procedure.json'], style, "--authored-procedure './procedure.json'") : null;
}

export function buildLetterPowerShell(sourceName: string, sourceSha: string, style: LetterStyle): string | null {
  return LETTER_STYLES.includes(style) ?
    buildPinnedPreview(sourceName, sourceSha, ['./letter.json'], style, "--authored-letter './letter.json'") : null;
}

export const BIBLIOGRAPHY_STYLES = [...PYTHON_PREVIEW_STYLES, 'referencefolio', 'citationcabinet'] as const;
export type BibliographyStyle = typeof BIBLIOGRAPHY_STYLES[number];
export function buildBibliographyPowerShell(sourceName: string, sourceSha: string, manifestSha: string, style: BibliographyStyle): string | null {
  return BIBLIOGRAPHY_STYLES.includes(style) ? buildPinnedPreview(sourceName, sourceSha, ['./bibliography.json'], style,
    "--authored-bibliography './bibliography.json'", [{ name: 'bibliography.json', sha: manifestSha }], 'bibliography-' + style) : null;
}

export function buildPublicHistoryPowerShell(sourceName: string, sourceSha: string, manifestSha: string, style: PublicHistoryStyle): string | null {
  return PUBLIC_HISTORY_STYLES.includes(style) ? buildPinnedPreview(sourceName, sourceSha, ['./history.json'], style,
    "--public-edition-history './history.json'", [{ name: 'history.json', sha: manifestSha }], 'history-' + style) : null;
}

export function buildCodeExamplePowerShell(sourceName: string, sourceSha: string, manifestSha: string, style: CodeExampleStyle): string | null {
  return CODE_EXAMPLE_STYLES.includes(style) ? buildPinnedPreview(sourceName, sourceSha, ['./code-example.json'], style,
    "--authored-code-example './code-example.json'", [{ name: 'code-example.json', sha: manifestSha }], 'code-example-' + style) : null;
}

export function buildResearchFolioPowerShell(sourceName: string, sourceSha: string, manifestSha: string, style: ResearchFolioStyle): string | null {
  return RESEARCH_FOLIO_STYLES.includes(style) ? buildPinnedPreview(sourceName, sourceSha, ['./papers.json'], style,
    "--authored-research-folio './papers.json'", [{ name: 'papers.json', sha: manifestSha }], 'research-' + style) : null;
}

export function buildMapPlatePowerShell(sourceName: string, sourceSha: string, pngName: string, pngSha: string, figureSha: string,
  legendSha: string, style: MapPlateStyle): string | null {
  if (!validLessonPngName(pngName) || !MAP_PLATE_STYLES.includes(style)) return null;
  const pins = [{ name: 'map-image.json', sha: figureSha }, { name: 'map-legend.json', sha: legendSha }, { name: pngName, sha: pngSha }];
  return buildPinnedPreview(sourceName, sourceSha, pins.map(pin => './' + pin.name), style,
    "--inline-figure './map-image.json' --authored-map-plate './map-legend.json'", pins, 'map-legend-' + style);
}

export function buildCastfolioPowerShell(sourceName: string, sourceSha: string, manifestSha: string, style: CastfolioStyle): string | null {
  return CASTFOLIO_STYLES.includes(style) ? buildPinnedPreview(sourceName, sourceSha, ['./cast.json'], style,
    "--authored-castfolio './cast.json'", [{ name: 'cast.json', sha: manifestSha }], 'cast-' + style) : null;
}

type FilePin = { name: string; sha: string };
const exactSha = (value: string) => value.length === 64 && /^[0-9a-f]+$/.test(value);

export function buildFigureCollectionPowerShell(sourceName: string, sourceSha: string, collectionSha: string,
  images: readonly FilePin[], style: FigureCollectionStyle, indexSha?: string): string | null {
  if (!FIGURE_COLLECTION_STYLES.includes(style) || images.length < (indexSha === undefined ? 1 : 2) || images.length > 8 ||
      new Set(images.map(image => image.name.toLowerCase())).size !== images.length ||
      new Set(images.map(image => image.sha)).size !== images.length || images.some(image => !validLessonPngName(image.name))) return null;
  const pins = [{ name: 'chapter-openers.json', sha: collectionSha }, ...images];
  if (indexSha !== undefined) pins.push({ name: 'figure-index.json', sha: indexSha });
  const args = "--inline-figure './chapter-openers.json'" + (indexSha === undefined ? "" : " --figure-index './figure-index.json'");
  return buildPinnedPreview(sourceName, sourceSha, pins.map(pin => './' + pin.name), style, args, pins, 'figures-' + style);
}

export function buildTranscriptCompositionPowerShell(sourceName: string, sourceSha: string, designSha: string,
  children: readonly FilePin[]): string | null {
  if (children.length !== 2 || new Set(children.map(file => file.name.toLowerCase())).size !== 2 ||
      children.some(file => !validCompositionChildName(file.name))) return null;
  return buildPinnedPreview(sourceName, sourceSha, ['./design.json', ...children.map(file => './' + file.name)], 'transcriptfolio',
    "--authored-composition './design.json'", [{ name: 'design.json', sha: designSha }, ...children]);
}

export function buildSelfCheckPowerShell(sourceName: string, sourceSha: string, style: SelfCheckStyle): string | null {
  return SELF_CHECK_STYLES.includes(style) ?
    buildPinnedPreview(sourceName, sourceSha, ['./self-check.json'], style, "--authored-self-check './self-check.json'") : null;
}

export function buildWitnessPowerShell(sourceName: string, sourceSha: string, manifestSha: string, style: WitnessStyle): string | null {
  return WITNESS_STYLES.includes(style) ? buildPinnedPreview(sourceName, sourceSha, ['./witness.json'], style,
    "--authored-witness-comparison './witness.json'", [{ name: 'witness.json', sha: manifestSha }], 'witness-' + style) : null;
}

function buildPinnedPreview(sourceName: string, sourceSha: string, manifests: readonly string[], style: string, args: string,
  pins: readonly FilePin[] = [], outputStem = style): string | null {
  if (!validSourceName(sourceName) || !exactSha(sourceSha) || pins.some(pin => !exactSha(pin.sha))) return null;
  return [
    '& {',
    '  $abfSource = ' + local(sourceName),
    '  foreach ($abfInput in @($abfSource, ' + manifests.map(name => "'" + name + "'").join(', ') + ')) {',
    "    if (-not (Test-Path -LiteralPath $abfInput -PathType Leaf)) { throw ('Missing input: ' + $abfInput) }",
    '  }',
    "  if ((Get-FileHash -LiteralPath $abfSource -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" + sourceSha +
      "') { throw 'Source TXT does not match the reviewed bytes.' }",
    ...pins.map(pin => "  if ((Get-FileHash -LiteralPath " + local(pin.name) + " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" +
      pin.sha + "') { throw 'Input does not match the reviewed bytes.' }"),
    "  $abfOut = './abf-" + outputStem + "-preview'",
    "  if (Test-Path -LiteralPath $abfOut) { throw 'Output folder already exists. Choose a new folder name.' }",
    '  $null = New-Item -ItemType Directory -Path $abfOut -ErrorAction Stop',
    '  autobookforge convert $abfSource ' + args + ' --style ' + style +
      ' --format epub --no-vertical --correct-level 0 --no-llm --no-cover --font-embed none --ornament none --output $abfOut',
    '}',
  ].join('\n');
}

export function buildExerciseEditionPowerShell(sourceName: string, sourceSha: string, edition: ExerciseEdition, teacherStyle?: "teacherfolio"): string | null {
  if (!validSourceName(sourceName) || sourceSha.length !== 64 || !/^[0-9a-f]+$/.test(sourceSha) ||
      !EXERCISE_EDITIONS.includes(edition) ||
      (teacherStyle !== undefined && (edition !== 'teacher' || teacherStyle !== 'teacherfolio'))) return null;
  return [
    '& {',
    '  $abfSource = ' + local(sourceName),
    "  foreach ($abfInput in @($abfSource, './workbook.json')) {",
    "    if (-not (Test-Path -LiteralPath $abfInput -PathType Leaf)) { throw ('Missing input: ' + $abfInput) }",
    '  }',
    "  if ((Get-FileHash -LiteralPath $abfSource -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" + sourceSha +
      "') { throw 'Exercise TXT does not match the reviewed bytes.' }",
    "  autobookforge exercise-edition $abfSource './workbook.json' --edition " + edition +
      (teacherStyle ? " --teacher-style teacherfolio -o './abf-workbook-teacherfolio.epub'" : " -o './abf-workbook-" + edition + ".epub'"),
    '}',
  ].join('\n');
}
