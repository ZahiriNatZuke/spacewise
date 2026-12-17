import { useEffect, useRef } from 'react';

import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import type { NodeView, OthersView } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import type { SizeMode } from './layout';
import { CATEGORY_LABEL } from './text';

interface Props {
  /** La carpeta cuyos elementos pequeños se listan. */
  folder: string;
  /** `null` mientras se leen; `false` si no se pudieron leer. */
  items: readonly NodeView[] | null | false;
  /** Lo que no cabe en la lista (se suma, no se detalla). */
  rest?: OthersView;
  sizeMode: SizeMode;
  onBack: () => void;
  /** Entra en una carpeta de la lista. */
  onOpen: (item: NodeView) => void;
}

/** Lo que agrupa «elementos pequeños»: una lista que se recorre con el teclado y se puede abrir. */
export function SmallItems({ folder, items, rest, sizeMode, onBack, onOpen }: Props) {
  const { t, bytes, number } = useI18n();
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  // Escape vuelve al mapa desde cualquier punto de la lista.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // Con un diálogo encima, Escape es de ese diálogo.
      if (e.key !== 'Escape' || e.defaultPrevented) return;
      if (document.querySelector('[role="dialog"], [role="alertdialog"], dialog[open]') !== null) {
        return;
      }
      onBack();
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [onBack]);
  const sizeOf = (n: { logical: number; on_disk: number }) =>
    sizeMode === 'disk' ? n.on_disk : n.logical;
  return (
    <section
      className="explorer-small"
      aria-label={t('explorer.smallTitle', { name: untrustedLabel(folder) })}
    >
      <div className="explorer-small-head">
        <button type="button" className="btn-sm" onClick={onBack}>
          {t('explorer.smallBack')}
        </button>
        <h2 ref={heading} tabIndex={-1} className="explorer-small-title">
          {t('explorer.smallTitle', { name: untrustedLabel(folder) })}
        </h2>
      </div>
      {items === null && <StateMessage kind="loading" title={t('explorer.smallLoading')} />}
      {items === false && (
        <p role="alert" className="explorer-detail-note">
          {t('explorer.smallError')}
        </p>
      )}
      {items !== null && items !== false && (
        <ul className="explorer-small-list">
          {items.map((item) => {
            const folderItem = item.kind === 'dir' && item.more === true;
            const name = <UntrustedText value={item.name} />;
            return (
              <li key={item.id}>
                {folderItem ? (
                  <button
                    type="button"
                    className="explorer-small-row"
                    aria-label={`${t('explorer.smallOpen')} ${untrustedLabel(item.name)}`}
                    onClick={() => onOpen(item)}
                  >
                    <span className="explorer-small-name">{name}</span>
                    <span className="explorer-small-cat">{t(CATEGORY_LABEL[item.category])}</span>
                    <span className="num">{bytes(sizeOf(item))}</span>
                  </button>
                ) : (
                  <div className="explorer-small-row" data-static="true">
                    <span className="explorer-small-name">{name}</span>
                    <span className="explorer-small-cat">{t(CATEGORY_LABEL[item.category])}</span>
                    <span className="num">{bytes(sizeOf(item))}</span>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {rest !== undefined && (
        <p className="explorer-detail-note">
          {t('explorer.smallMore', { count: number(rest.count), size: bytes(sizeOf(rest)) })}
        </p>
      )}
    </section>
  );
}
