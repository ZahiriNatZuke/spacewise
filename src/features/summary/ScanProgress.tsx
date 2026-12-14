import type { CSSProperties } from 'react';

import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import type { DriveDto, FinalStep, ProgressEvent } from '../../ipc/types';
import type { MessageKey } from '../../i18n';
import { liveSegments, formatElapsed, scanPercent, usedBytes } from './scan-model';
import { LABEL, ribStyle, StowScale } from './StowBar';

/** Cuántas carpetas muestra «Lo más grande hasta ahora» (maqueta: cinco; algo más con ventana alta). */
const TOP_ROWS = 6;
/** El lector de pantalla oye el avance de diez en diez por ciento, no cada medio segundo. */
const ANNOUNCE_STEP = 10;

/** Pasos tras el recorrido, en el orden en que llegan. */
const FINAL_STEPS: readonly FinalStep[] = ['tree', 'rules', 'protected', 'sizes'];
const FINAL_STEP_LABEL: Record<FinalStep, MessageKey> = {
  tree: 'summary.finalStep.tree',
  rules: 'summary.finalStep.rules',
  protected: 'summary.finalStep.protected',
  sizes: 'summary.finalStep.sizes',
};

interface Props {
  drive: DriveDto;
  progress: ProgressEvent | null;
  /** Tiempo transcurrido desde que se pidió el escaneo: lo cuenta el frontend, segundo a segundo. */
  elapsedMs: number;
}

/**
 * Estado de escaneo (maqueta «resumen-escaneo»): la barra de estiba que se llena por categoría con
 * lo que falta por analizar en gris, la línea de estado y las carpetas mayores hasta ahora. Se
 * actualiza con `scan://progress`; «Cancelar análisis» está en la cabecera de la unidad.
 */
export function ScanProgress({ drive, progress, elapsedMs }: Props) {
  const { t, bytes, number } = useI18n();
  const capacity = drive.total_bytes;
  const used = usedBytes(drive);
  const analyzed = progress?.allocated_bytes ?? 0;
  const finalizing = progress?.done === true;
  const percent = finalizing ? null : scanPercent(analyzed, used);
  const segments = liveSegments(progress?.categories ?? []);
  const pending = Math.max(0, used - analyzed);
  const files = progress === null ? 0 : Math.max(0, progress.entries - progress.directories);
  const announced = Math.floor((percent ?? 0) / ANNOUNCE_STEP) * ANNOUNCE_STEP;
  const summary = t('summary.scanAnalyzed', { done: bytes(analyzed), used: bytes(used) });
  const phaseText = finalizing ? t('summary.scanFinalizing') : t('summary.scanIndeterminate');
  // Tras el recorrido el backend dice en qué paso está: sin eso la pantalla parecía parada.
  const step = finalizing ? progress?.finalizing : undefined;
  const stepName = step === undefined ? null : t(FINAL_STEP_LABEL[step.step]);
  const stepText =
    step === undefined || stepName === null
      ? null
      : t('summary.finalStepLine', {
          n: FINAL_STEPS.indexOf(step.step) + 1,
          steps: FINAL_STEPS.length,
          what:
            step.total > 0
              ? t('summary.finalStepCount', {
                  what: stepName,
                  done: number(Math.min(step.done, step.total), 0),
                  total: number(step.total, 0),
                })
              : stepName,
        });
  const top = (progress?.top ?? []).slice(0, TOP_ROWS);

  return (
    <>
      <section className="stow scanning" aria-labelledby="scan-bar-title" aria-busy="true">
        <h2 id="scan-bar-title" className="visually-hidden">
          {t('summary.scanBarTitle')}
        </h2>
        <StowScale capacity={capacity} />
        <div
          className="stow-bar"
          data-live="true"
          role="progressbar"
          aria-labelledby="scan-bar-title"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={percent ?? undefined}
          aria-valuetext={
            percent === null
              ? phaseText
              : t('summary.scanValueText', { summary, percent: number(percent, 0) })
          }
          style={ribStyle(capacity)}
        >
          {segments.map((s) => (
            <div
              key={s.key}
              className="stow-seg"
              data-category={s.key}
              style={{ flexGrow: s.bytes }}
              title={`${t(LABEL[s.key])}: ${bytes(s.bytes)}`}
            >
              {capacity > 0 && s.bytes / capacity > 0.07 && (
                <span className="stow-seg-label" aria-hidden="true">
                  {t(LABEL[s.key])}
                </span>
              )}
            </div>
          ))}
          <div
            className="stow-seg"
            data-category="pending"
            style={{ flexGrow: pending }}
            title={t('summary.scanPending')}
          />
          <div className="stow-seg" data-category="free" style={{ flexGrow: drive.free_bytes }} />
        </div>
        <div className="progress-line">
          <span>
            <i className="live" aria-hidden="true" />
            {progress === null ? (
              t('summary.scanWaiting')
            ) : (
              <>
                <b className="num">{bytes(analyzed)}</b>{' '}
                {percent === null
                  ? t('summary.scanAnalyzedPlain')
                  : t('summary.scanAnalyzedOf', { used: bytes(used) })}
              </>
            )}
          </span>
          <span className="num">{percent === null ? phaseText : `${number(percent, 0)} %`}</span>
          {stepText !== null && (
            <span className="scan-step" data-step={step?.step}>
              {stepText}
            </span>
          )}
          <span className="num">{t('summary.scanFiles', { count: number(files, 0) })}</span>
          <span className="num">{t('summary.elapsed', { time: formatElapsed(elapsedMs) })}</span>
          {progress?.current_path !== undefined && progress.current_path !== '' && (
            <span className="scan-reading" title={untrustedLabel(progress.current_path)}>
              <UntrustedText value={t('summary.reading', { path: progress.current_path })} />
            </span>
          )}
        </div>
        <p role="status" className="visually-hidden">
          {percent === null
            ? stepName === null
              ? phaseText
              : `${phaseText} ${stepName}`
            : t('summary.scanAnnounce', { percent: number(announced, 0) })}
        </p>
      </section>
      <section className="section" aria-labelledby="scan-top-title">
        <div className="section-h">
          <h2 id="scan-top-title" className="section-title">
            {t('summary.scanLargest')}
          </h2>
          <p className="section-hint">{t('summary.scanTopHint')}</p>
        </div>
        <table className="scan-table">
          <thead>
            <tr>
              <th scope="col">{t('summary.colItem')}</th>
              <th scope="col">{t('summary.colCategory')}</th>
              <th scope="col" className="scan-size">
                {t('summary.colSize')}
              </th>
            </tr>
          </thead>
          <tbody>
            {top.length === 0 ? (
              <tr>
                <td colSpan={3} className="scan-empty">
                  {t('summary.scanWaiting')}
                </td>
              </tr>
            ) : (
              top.map((node) => (
                <tr key={node.name}>
                  <td>
                    <span
                      className="what"
                      data-category={node.category}
                      style={{ '--c': `var(--color-cat-${node.category})` } as CSSProperties}
                    >
                      <i className="sw" aria-hidden="true" />
                      <b>
                        <UntrustedText value={`${drive.letter}:\\${node.name}`} />
                      </b>
                    </span>
                  </td>
                  <td className="scan-cat">
                    {node.category in LABEL ? t(LABEL[node.category]) : node.category}
                  </td>
                  <td className="num scan-size">{bytes(node.allocated_bytes)}</td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </section>
    </>
  );
}
