import { untrustedText } from '../../lib/untrusted-text';
import { parseReleaseNotes, type Inline } from './release-notes';

function Text({ parts }: { parts: Inline[] }) {
  return (
    <>
      {parts.map((part, i) =>
        part.strong ? (
          <strong key={i}>{untrustedText(part.text)}</strong>
        ) : (
          <span key={i}>{untrustedText(part.text)}</span>
        ),
      )}
    </>
  );
}

/** Notas de versión con títulos, viñetas y negrita, sin HTML ni enlaces (ver `release-notes.ts`). */
export function ReleaseNotes({ notes }: { notes: string }) {
  return (
    <div className="settings-notes release-notes" dir="auto">
      {parseReleaseNotes(notes).map((block, i) => {
        if (block.kind === 'heading')
          return (
            <h4 key={i} className="release-notes-heading">
              <Text parts={block.text} />
            </h4>
          );
        if (block.kind === 'list')
          return (
            <ul key={i} className="release-notes-list">
              {block.items.map((item, j) => (
                <li key={j}>
                  <Text parts={item} />
                </li>
              ))}
            </ul>
          );
        return (
          <p key={i} className="release-notes-paragraph">
            <Text parts={block.text} />
          </p>
        );
      })}
    </div>
  );
}
