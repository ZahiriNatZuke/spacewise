import { useI18n } from '../../i18n';
import type { CandidateDto, ProtectedZoneDto } from '../../ipc/types';
import { StateMessage } from '../../components/StateMessage';
import { untrustedLabel } from '../../lib/untrusted-text';
import { CandidateTable } from '../cleanup/CandidateTable';
import { isExecutable } from '../cleanup/cleanup-model';
import { segmentKeyOf, type SegmentKey } from './model';

interface Props {
  items: CandidateDto[];
  zones?: readonly ProtectedZoneDto[];
  /** Ids marcados. Sin esta prop la tabla es solo informativa. */
  selected?: ReadonlySet<number>;
  onToggle?: (id: number) => void;
  /** Categoría señalada en la barra, la leyenda o una fila; el resto de filas se atenúa. */
  active?: SegmentKey | null;
  onActive?: (key: SegmentKey | null) => void;
}

/**
 * «Qué puedes recuperar», por espacio recuperable (REQ-015), con la misma tabla que Limpieza. Cada
 * fila ejecutable lleva su casilla (maqueta resumen.html): lo marcado va a la barra de acción.
 */
export function Recommendations({
  items,
  zones = [],
  selected,
  onToggle,
  active = null,
  onActive,
}: Props) {
  const { t } = useI18n();
  const sorted = [...items].sort((a, b) => b.freeable_bytes - a.freeable_bytes);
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
  return (
    <section className="recs" aria-labelledby="recs-title">
      <div className="section-h">
        <h2 id="recs-title" className="section-title">
          {t('summary.recsTitle')}
        </h2>
        <p className="section-hint">{t('summary.recsHint')}</p>
      </div>
      {sorted.length === 0 ? (
        <StateMessage title={t('summary.recsEmpty')} />
      ) : (
        <CandidateTable
          items={sorted}
          zones={zones}
          labelledBy="recs-title"
          renderSelect={renderSelect}
          onRowActive={
            onActive === undefined
              ? undefined
              : (c) => onActive(c === null ? null : segmentKeyOf(c.category))
          }
          isDimmed={active === null ? undefined : (c) => segmentKeyOf(c.category) !== active}
        />
      )}
    </section>
  );
}
