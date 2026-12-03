// Saca de CHANGELOG.md la sección de una versión (formato Keep a Changelog) para las notas de la release.
// Falla con un mensaje claro si la sección no existe o está vacía. Sin dependencias.

const SECTION = /^## \[([^\]]+)\]/;

export function extractSection(changelog, version) {
  const lines = changelog.replace(/^\uFEFF/, '').split(/\r?\n/);
  const start = lines.findIndex((l) => {
    const m = SECTION.exec(l);
    return m !== null && m[1] === version;
  });
  if (start === -1) {
    throw new Error(`CHANGELOG.md no tiene la sección "## [${version}]"`);
  }
  let end = lines.length;
  for (let i = start + 1; i < lines.length; i++) {
    // La siguiente versión, o los enlaces de referencia del final ("[0.1.0]: https://...").
    if (SECTION.test(lines[i]) || /^\[[^\]]+\]:\s/.test(lines[i])) {
      end = i;
      break;
    }
  }
  const body = lines
    .slice(start + 1, end)
    .join('\n')
    .trim();
  if (!body) {
    throw new Error(`La sección "## [${version}]" de CHANGELOG.md está vacía`);
  }
  return body;
}
