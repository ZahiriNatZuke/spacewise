// Builds the title and body of the GitHub issue. Nothing here can mention, link or format:
// every received value goes inside a code block whose fence the content cannot close.

export const LABELS = ['crash-report', 'bug'];

export function markerFor(signature) {
  return `<!-- spacewise-report:${signature} -->`;
}

// Only the kind and the start of the signature: a title carries no text of the report.
export function titleFor(report, signature) {
  return `[${report.kind}] crash report ${signature.slice(0, 8)}`;
}

function fenceFor(text) {
  let longest = 0;
  for (const run of text.match(/`+/g) ?? []) longest = Math.max(longest, run.length);
  return '`'.repeat(Math.max(3, longest + 1));
}

export function bodyFor(report, signature, count, versions) {
  const block = [
    `kind: ${report.kind}`,
    `place: ${report.place}`,
    `version: ${report.version}`,
    `install: ${report.install}`,
    `windows: ${report.windows}`,
    `arch: ${report.arch}`,
    `lang: ${report.lang}`,
    `message: ${report.message}`,
    '',
    `Occurrences: ${count}`,
    `Versions seen: ${versions.join(', ')}`,
  ].join('\n');
  const fence = fenceFor(block);
  return [
    markerFor(signature),
    '',
    'This issue was generated automatically from a crash report that the user chose to send.',
    'The app builds it without file names, paths, user names or computer names.',
    '',
    `${fence}text`,
    block,
    fence,
    '',
  ].join('\n');
}
