import { localProjectDirectory, projectPowerShellLiteral } from './studioNativeProjectStarter';

export type SeriesResolverFields = { directory: string; seriesBlake3: string; bookId: string };
const bookId = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}(?![\s\S])/;
const digest = /^[a-f0-9]{64}(?![\s\S])/;

export function prepareNativeSeriesResolver(fields: SeriesResolverFields) {
  const root = localProjectDirectory(fields.directory);
  if (!root || !digest.test(fields.seriesBlake3) || !bookId.test(fields.bookId)) return null;
  return { root, seriesBlake3: fields.seriesBlake3, bookId: fields.bookId,
    command: '& abf-series-resolve ' + [root, fields.seriesBlake3, fields.bookId].map(projectPowerShellLiteral).join(' ') };
}
