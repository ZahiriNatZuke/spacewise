import { Fragment, useState, type ReactNode } from 'react';

import { useI18n } from '../../i18n';
import { pickLocalized } from '../../i18n/format';
import type { CandidateDto, ProtectedZoneDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { ruleLoses, ruleName } from '../rule-name';
import { nextSort, sortCandidates, type SortKey, type SortState } from './candidate-sort';
import './candidate-table.css';

interface CandidateTableProps {
  items: readonly CandidateDto[];
  /** Contenido de la primera columna (la casilla). Sin esta prop la tabla no tiene esa columna. */
  renderSelect?: (candidate: CandidateDto) => ReactNode;
  /** Más contenido para el detalle desplegado (guía, acción oficial, «Abrir Configuración»). */
  renderDetail?: (candidate: CandidateDto) => ReactNode;
  /** Zonas protegidas: filas con candado y rayado, sin casilla ni acciones. */
  zones?: readonly ProtectedZoneDto[];
  /** Id del encabezado que nombra la tabla. */
  labelledBy?: string;
  /** Filas que arrancan desplegadas. */
  initialOpen?: readonly number[];
  /** El puntero o el foco entran (candidato) o salen (`null`) de una fila: el Resumen atenúa la barra. */
  onRowActive?: (candidate: CandidateDto | null) => void;
  /** Filas que se ven atenuadas (el resto está señalado en la barra o la leyenda). */
  isDimmed?: (candidate: CandidateDto) => boolean;
  /** Zonas protegidas que se ven atenuadas, con la misma regla que `isDimmed`. */
  isZoneDimmed?: (zone: ProtectedZoneDto) => boolean;
  /** Contenido de la cabecera de la columna de casillas («elegir todo»). */
  selectAll?: ReactNode;
  /**
   * Cabeceras que ordenan (REQ-104): «Se libera», «Riesgo» y «Se regenera» ordenan las filas y «Qué
   * es» vuelve al orden en que llegan. Sin esta prop las cabeceras son texto.
   */
  sortable?: boolean;
}

/** Ruta acortada por el medio: la unidad, «…» y las dos últimas carpetas. */
function shortPath(path: string): string {
  const parts = path.split(/[\\/]+/).filter((p) => p !== '');
  if (parts.length <= 3) return path;
  const sep = '\\';
  return [parts[0], '…', ...parts.slice(-2)].join(sep);
}

function Chevron() {
  return (
    <svg className="cand-chev" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M6 3.5 10.5 8 6 12.5" />
    </svg>
  );
}

function LockIcon() {
  return (
    <svg className="cand-lock-icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M4 7.5h8v6H4zM5.5 7.5V5.2a2.5 2.5 0 0 1 5 0v2.3" />
    </svg>
  );
}

/** Flecha de la cabecera ordenada: abajo `desc`, arriba `asc`; sin orden, las dos tenues. */
function SortMark({ dir }: { dir: 'desc' | 'asc' | 'none' }) {
  return (
    <svg className="cand-sort-mark" data-dir={dir} viewBox="0 0 16 16" aria-hidden="true">
      {dir !== 'asc' && <path d="M4.5 9.5 8 13l3.5-3.5" />}
      {dir !== 'desc' && <path d="M4.5 6.5 8 3l3.5 3.5" />}
    </svg>
  );
}

type AriaSort = 'ascending' | 'descending' | 'other' | undefined;

/**
 * Tabla «manifiesto» de candidatos a limpieza (maquetas resumen.html y limpieza.html): casilla,
 * filete, nombre y ruta, «se libera», riesgo y «se regenera», con una fila de detalle desplegable
 * («Qué se pierde / Dónde está / Cómo se limpia»). La comparten Resumen y Limpieza.
 */
export function CandidateTable({
  items,
  renderSelect,
  renderDetail,
  labelledBy,
  initialOpen,
  zones = [],
  onRowActive,
  isDimmed,
  isZoneDimmed,
  selectAll,
  sortable = false,
}: CandidateTableProps) {
  const { t, lang, bytes } = useI18n();
  const [open, setOpen] = useState<ReadonlySet<number>>(() => new Set(initialOpen));
  // El orden es solo de la vista: las filas conservan su id, así que la casilla, el detalle abierto
  // y el señalado de la barra siguen con su fila al reordenar.
  const [sort, setSort] = useState<SortState>(null);
  const columns = renderSelect === undefined ? 5 : 6;
  const rows = sortable ? sortCandidates(items, sort) : items;

  const toggle = (id: number) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const how = (c: CandidateDto) =>
    c.actionability.kind === 'elevated'
      ? t('cleanup.elevated.how')
      : c.actionability.kind === 'informative'
        ? t(`cleanup.informative.${c.actionability.reason ?? 'dangerous'}`)
        : t(`cleanup.method.${c.method}`);

  // Varias filas con el mismo nombre (una por biblioteca o carpeta) se distinguen por la ruta; cada
  // fila sigue siendo un candidato del plan, así que no se agrupan.
  const nameCount = new Map<string, number>();
  for (const c of items) {
    const n = ruleName(c, lang, t);
    nameCount.set(n, (nameCount.get(n) ?? 0) + 1);
  }
  const describe = (c: CandidateDto) => {
    if (c.desc_es === undefined || c.desc_en === undefined) return c.path;
    const text = pickLocalized({ es: c.desc_es, en: c.desc_en }, lang);
    return (nameCount.get(ruleName(c, lang, t)) ?? 0) > 1 ? `${text} · ${shortPath(c.path)}` : text;
  };

  const zoneName = (z: ProtectedZoneDto) =>
    z.name_es !== undefined && z.name_en !== undefined
      ? pickLocalized({ es: z.name_es, en: z.name_en }, lang)
      : z.name;

  const ariaSort = (key: SortKey): AriaSort =>
    sort?.key !== key ? undefined : sort.dir === 'desc' ? 'descending' : 'ascending';
  const header = (
    key: SortKey,
    label: 'cleanup.col.frees' | 'cleanup.col.risk' | 'cleanup.col.regenerates',
    className?: string,
  ) => (
    <th scope="col" className={className} aria-sort={sortable ? ariaSort(key) : undefined}>
      {sortable ? (
        <button
          type="button"
          className="cand-sort"
          data-sort={key}
          title={t('cleanup.sort.by')}
          onClick={() => setSort((prev) => nextSort(prev, key))}
        >
          {t(label)}
          <SortMark dir={sort?.key === key ? sort.dir : 'none'} />
        </button>
      ) : (
        t(label)
      )}
    </th>
  );

  return (
    <table className="cand-table" aria-labelledby={labelledBy}>
      <thead>
        <tr>
          {renderSelect !== undefined && <td className="cand-cb">{selectAll}</td>}
          <th scope="col" aria-sort={sortable && sort === null ? 'other' : undefined}>
            {sortable ? (
              <button
                type="button"
                className="cand-sort"
                title={t('cleanup.sort.default')}
                onClick={() => setSort(null)}
              >
                {t('cleanup.col.what')}
              </button>
            ) : (
              t('cleanup.col.what')
            )}
          </th>
          {header('size', 'cleanup.col.frees', 'cand-r')}
          {header('risk', 'cleanup.col.risk')}
          {header('regen', 'cleanup.col.regenerates')}
          <td className="cand-exp-col" />
        </tr>
      </thead>
      <tbody>
        {rows.map((c) => {
          const name = ruleName(c, lang, t);
          const loses = ruleLoses(c, lang, t);
          const isOpen = open.has(c.id);
          const detailId = `cand-detail-${c.id}`;
          return (
            <Fragment key={c.id}>
              <tr
                className="cand-row"
                data-cand-id={c.id}
                data-open={isOpen ? 'true' : 'false'}
                data-protected={c.protected ? 'true' : 'false'}
                data-actionability={c.actionability.kind}
                data-dim={isDimmed?.(c) === true ? 'true' : undefined}
                onMouseEnter={onRowActive === undefined ? undefined : () => onRowActive(c)}
                onMouseLeave={onRowActive === undefined ? undefined : () => onRowActive(null)}
                onFocus={onRowActive === undefined ? undefined : () => onRowActive(c)}
                onBlur={onRowActive === undefined ? undefined : () => onRowActive(null)}
              >
                {renderSelect !== undefined && <td className="cand-cb">{renderSelect(c)}</td>}
                <td className="cand-what-cell">
                  <div className="cand-what">
                    <i
                      className="cand-sw"
                      data-category={c.category ?? 'other'}
                      aria-hidden="true"
                    />
                    <div className="cand-text">
                      <b className="cand-name">
                        <UntrustedText value={name} />
                      </b>
                      <small className="cand-path">
                        <UntrustedText value={describe(c)} />
                      </small>
                    </div>
                  </div>
                </td>
                <td className="cand-r">
                  <span className="num cand-size">{bytes(c.freeable_bytes)}</span>
                </td>
                <td>
                  {c.protected ? (
                    <span className="mark-cell cand-locked">
                      <span
                        className="lock"
                        role="img"
                        aria-label={t('summary.protected')}
                        title={t('explorer.protected')}
                      >
                        <LockIcon />
                      </span>
                      <span aria-hidden="true">{t('summary.protected')}</span>
                    </span>
                  ) : (
                    <span className="mark-cell risk" data-risk={c.risk}>
                      <i className="mk" aria-hidden="true" />
                      {t(`cleanup.risk.${c.risk}`)}
                    </span>
                  )}
                </td>
                <td>
                  <span className="mark-cell regen" data-regen={c.regenerates ? 'yes' : 'no'}>
                    <i className="mk" aria-hidden="true" />
                    {c.regenerates ? t('cleanup.yes') : t('cleanup.no')}
                  </span>
                </td>
                <td className="cand-exp-col">
                  {!c.protected && (
                    <button
                      type="button"
                      className="cand-exp btn-ghost"
                      aria-expanded={isOpen}
                      aria-controls={detailId}
                      aria-label={`${t('cleanup.col.details')}: ${untrustedLabel(name)}`}
                      onClick={() => toggle(c.id)}
                    >
                      <Chevron />
                    </button>
                  )}
                </td>
              </tr>
              {!c.protected && (
                <tr className="cand-detail" id={detailId} hidden={!isOpen}>
                  <td colSpan={columns}>
                    <dl className="cand-dl">
                      <dt>{t('cleanup.loses')}</dt>
                      <dd>
                        {loses === null ? (
                          t('summary.losesUnknown')
                        ) : (
                          <UntrustedText value={loses} />
                        )}
                      </dd>
                      <dt>{t('cleanup.where')}</dt>
                      <dd className="cand-where">
                        <UntrustedText value={c.path} />
                      </dd>
                      <dt>{t('cleanup.how')}</dt>
                      <dd>{how(c)}</dd>
                    </dl>
                    {renderDetail?.(c)}
                  </td>
                </tr>
              )}
            </Fragment>
          );
        })}
        {zones.map((z) => (
          <tr
            key={`zone-${z.node_id}`}
            className="cand-row cand-zone"
            data-protected="true"
            data-zone-id={z.node_id}
            data-dim={isZoneDimmed?.(z) === true ? 'true' : undefined}
          >
            {renderSelect !== undefined && <td className="cand-cb" />}
            <td className="cand-what-cell">
              <div className="cand-what">
                <i className="cand-sw" aria-hidden="true" />
                <div className="cand-text">
                  <b className="cand-name">
                    <UntrustedText value={zoneName(z)} />
                  </b>
                  <small className="cand-path">
                    <UntrustedText value={z.path} />
                  </small>
                </div>
              </div>
            </td>
            <td className="cand-r">
              <span className="num cand-size">{bytes(z.on_disk)}</span>
            </td>
            <td>
              <span className="mark-cell cand-locked">
                <span
                  className="lock"
                  role="img"
                  aria-label={t('summary.protected')}
                  title={t('explorer.protected')}
                >
                  <LockIcon />
                </span>
                <span aria-hidden="true">{t('summary.protected')}</span>
              </span>
            </td>
            <td />
            <td className="cand-exp-col" />
          </tr>
        ))}
      </tbody>
    </table>
  );
}
