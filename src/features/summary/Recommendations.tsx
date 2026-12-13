import { useLayoutEffect, useRef } from 'react';

import { useI18n } from '../../i18n';
import type { CandidateDto, ProtectedZoneDto } from '../../ipc/types';
import { StateMessage } from '../../components/StateMessage';
import { untrustedLabel } from '../../lib/untrusted-text';
import { CandidateTable } from '../cleanup/CandidateTable';
import { isExecutable } from '../cleanup/cleanup-model';
import { byBarOrder, segmentKeyOf, type SegmentKey } from './model';
import { LABEL } from './StowBar';

interface Props {
  items: CandidateDto[];
  zones?: readonly ProtectedZoneDto[];
  /** Ids marcados. Sin esta prop la tabla es solo informativa. */
  selected?: ReadonlySet<number>;
  onToggle?: (id: number) => void;
  /** Marca o desmarca de una vez estas filas (la casilla «elegir todo» de la cabecera). */
  onToggleMany?: (ids: readonly number[], on: boolean) => void;
  /** Categoría señalada en la barra, la leyenda o una fila; el resto de filas se atenúa. */
  active?: SegmentKey | null;
  onActive?: (key: SegmentKey | null) => void;
  /** Categoría elegida con un clic en la barra o la leyenda: solo se listan sus filas. */
  filter?: SegmentKey | null;
  onClearFilter?: () => void;
}

/** Casilla de cabecera: marcada si están todas, a medias si hay alguna. */
function SelectAll({
  ids,
  selected,
  onToggleMany,
}: {
  ids: readonly number[];
  selected: ReadonlySet<number>;
  onToggleMany: (ids: readonly number[], on: boolean) => void;
}) {
  const { t } = useI18n();
  const ref = useRef<HTMLInputElement>(null);
  const count = ids.filter((id) => selected.has(id)).length;
  const all = ids.length > 0 && count === ids.length;
  const some = count > 0 && !all;
  // Antes de pintar: con `useEffect` la casilla se veía un instante sin marcar.
  useLayoutEffect(() => {
    if (ref.current !== null) ref.current.indeterminate = some;
  }, [some]);
  if (ids.length === 0) return null;
  return (
    <input
      ref={ref}
      type="checkbox"
      className="chk"
      aria-label={t('summary.selectAll')}
      title={t('summary.selectAll')}
      checked={all}
      onChange={() => onToggleMany(ids, !all)}
    />
  );
}

/**
 * «Qué puedes recuperar» (REQ-015), con la misma tabla que Limpieza. Por defecto va en el orden de la
 * barra: por categoría y, dentro de cada una, por espacio recuperable (REQ-103); las cabeceras «Se
 * libera», «Riesgo» y «Se regenera» la reordenan (REQ-104). Cada fila ejecutable lleva su casilla
 * (maqueta resumen.html): lo marcado va a la barra de acción. Un clic en una categoría de la barra
 * deja solo sus filas, con un aviso para volver a verlas todas.
 */
export function Recommendations({
  items,
  zones = [],
  selected,
  onToggle,
  onToggleMany,
  active = null,
  onActive,
  filter = null,
  onClearFilter,
}: Props) {
  const { t } = useI18n();
  const sorted = byBarOrder(items);
  const shown =
    filter === null ? sorted : sorted.filter((c) => segmentKeyOf(c.category) === filter);
  const renderSelect =
    selected === undefined || onToggle === undefined
      ? undefined
      : (c: CandidateDto) =>
          isExecutable(c) ? (
            <input
              type="checkbox"
              className="chk"
              aria-label={t('cleanup.choose', { name: untrustedLabel(c.path) })}
              checked={selected.has(c.id)}
              onChange={() => onToggle(c.id)}
            />
          ) : null;
  const selectAll =
    selected === undefined || onToggleMany === undefined ? undefined : (
      <SelectAll
        ids={shown.filter(isExecutable).map((c) => c.id)}
        selected={selected}
        onToggleMany={onToggleMany}
      />
    );
  return (
    <section className="recs" aria-labelledby="recs-title">
      <div className="section-h">
        <h2 id="recs-title" className="section-title">
          {t('summary.recsTitle')}
        </h2>
        <p className="section-hint">{t('summary.recsHint')}</p>
      </div>
      {filter !== null && (
        <p role="status" className="recs-filter">
          <span>
            {t('summary.filterOn', {
              category: t(LABEL[filter]),
              shown: shown.length,
              total: sorted.length,
            })}
          </span>
          {onClearFilter !== undefined && (
            <button type="button" className="btn-ghost btn-sm" onClick={onClearFilter}>
              {t('summary.filterClear')}
            </button>
          )}
        </p>
      )}
      {sorted.length === 0 ? (
        <StateMessage title={t('summary.recsEmpty')} />
      ) : shown.length === 0 ? (
        <StateMessage title={t('summary.filterEmpty', { category: t(LABEL[filter ?? 'other']) })} />
      ) : (
        <CandidateTable
          items={shown}
          zones={filter === null ? zones : []}
          labelledBy="recs-title"
          sortable
          renderSelect={renderSelect}
          selectAll={selectAll}
          onRowActive={
            onActive === undefined
              ? undefined
              : (c) => onActive(c === null ? null : segmentKeyOf(c.category))
          }
          isDimmed={
            active === null || filter !== null
              ? undefined
              : (c) => segmentKeyOf(c.category) !== active
          }
          // Las zonas protegidas no tienen categoría: con una categoría señalada se atenúan siempre.
          isZoneDimmed={active === null || filter !== null ? undefined : () => true}
        />
      )}
    </section>
  );
}
