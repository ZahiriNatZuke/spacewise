import { Fragment, useState, type ReactNode } from 'react';

import { useI18n } from '../../i18n';
import type { CandidateDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { ruleLoses, ruleName } from '../rule-name';
import './candidate-table.css';

interface CandidateTableProps {
  items: readonly CandidateDto[];
  /** Contenido de la primera columna (la casilla). Sin esta prop la tabla no tiene esa columna. */
  renderSelect?: (candidate: CandidateDto) => ReactNode;
  /** Más contenido para el detalle desplegado (guía, acción oficial, «Abrir Configuración»). */
  renderDetail?: (candidate: CandidateDto) => ReactNode;
  /** Id del encabezado que nombra la tabla. */
  labelledBy?: string;
  /** Filas que arrancan desplegadas. */
  initialOpen?: readonly number[];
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
}: CandidateTableProps) {
  const { t, lang, bytes } = useI18n();
  const [open, setOpen] = useState<ReadonlySet<number>>(() => new Set(initialOpen));
  const columns = renderSelect === undefined ? 5 : 6;

  const toggle = (id: number) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const how = (c: CandidateDto) =>
    c.actionability.kind === 'informative'
      ? t(`cleanup.informative.${c.actionability.reason ?? 'dangerous'}`)
      : t(`cleanup.method.${c.method}`);

  return (
    <table className="cand-table" aria-labelledby={labelledBy}>
      <thead>
        <tr>
          {renderSelect !== undefined && <td className="cand-cb" />}
          <th scope="col">{t('cleanup.col.what')}</th>
          <th scope="col" className="cand-r">
            {t('cleanup.col.frees')}
          </th>
          <th scope="col">{t('cleanup.col.risk')}</th>
          <th scope="col">{t('cleanup.col.regenerates')}</th>
          <td className="cand-exp-col" />
        </tr>
      </thead>
      <tbody>
        {items.map((c) => {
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
              >
                {renderSelect !== undefined && <td className="cand-cb">{renderSelect(c)}</td>}
                <td className="cand-what-cell">
                  <div className="cand-what">
                    <i className="cand-sw" aria-hidden="true" />
                    <div className="cand-text">
                      <b className="cand-name">
                        <UntrustedText value={name} />
                      </b>
                      <small className="cand-path">
                        <UntrustedText value={c.path} />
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
      </tbody>
    </table>
  );
}
