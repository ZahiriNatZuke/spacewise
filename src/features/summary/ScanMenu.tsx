import { useEffect, useId, useRef, useState } from 'react';

import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import type { DriveDto } from '../../ipc/types';
import { canScan, hasMft } from './DriveList';

/**
 * Este disco admite el análisis como administrador: hay ayudante junto a la app y el disco tiene
 * MFT. Un disco de red, o un USB en exFAT o FAT32, se recorre sin permisos (REQ-099 de la 0.3).
 */
export function useElevatedScan(drive: DriveDto | undefined): boolean {
  const { api } = useApp();
  const [available, setAvailable] = useState(false);
  useEffect(() => {
    let alive = true;
    api.elevationAvailable().then(
      (ok) => alive && setAvailable(ok),
      () => alive && setAvailable(false),
    );
    return () => {
      alive = false;
    };
  }, [api]);
  return (
    available && drive !== undefined && drive.class !== 'network' && canScan(drive) && hasMft(drive)
  );
}

/**
 * El disco admitiría el análisis como administrador, pero la carpeta de Spacewise admite escritura
 * de otras cuentas (o su volumen no tiene permisos): la app no pide permisos de administrador desde
 * ahí, y el menú lo explica en vez de esconder la opción.
 */
export function useElevationBlocked(drive: DriveDto | undefined): boolean {
  const { api } = useApp();
  const [blocked, setBlocked] = useState(false);
  useEffect(() => {
    let alive = true;
    api.elevationStatus().then(
      (status) => alive && setBlocked(status === 'open_folder'),
      () => alive && setBlocked(false),
    );
    return () => {
      alive = false;
    };
  }, [api]);
  return (
    blocked && drive !== undefined && drive.class !== 'network' && canScan(drive) && hasMft(drive)
  );
}

interface Props {
  primary?: boolean;
  disabled?: boolean;
  /** Se puede analizar como administrador: aparece el menú. */
  elevated: boolean;
  /** No se puede por la carpeta de la app: el menú aparece con la opción apagada y el motivo. */
  blocked?: boolean;
  /** `true`: como administrador. */
  onScan: (asAdmin: boolean) => void;
}

/** «Analizar ahora» y, al lado, un menú con el análisis como administrador (REQ-024). */
export function ScanMenu({
  primary = false,
  disabled = false,
  elevated,
  blocked = false,
  onScan,
}: Props) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const id = useId();
  const look = primary ? 'btn-primary' : undefined;

  useEffect(() => {
    if (!open) return undefined;
    box.current?.querySelector<HTMLElement>('.scan-menu button')?.focus();
    const outside = (event: PointerEvent) => {
      if (!box.current?.contains(event.target as Node)) setOpen(false);
    };
    const moved = (event: FocusEvent) => {
      if (!box.current?.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      setOpen(false);
      toggle.current?.focus();
    };
    document.addEventListener('pointerdown', outside);
    document.addEventListener('focusin', moved);
    document.addEventListener('keydown', escape);
    return () => {
      document.removeEventListener('pointerdown', outside);
      document.removeEventListener('focusin', moved);
      document.removeEventListener('keydown', escape);
    };
  }, [open]);

  const choose = (asAdmin: boolean) => {
    setOpen(false);
    onScan(asAdmin);
  };

  return (
    <div className="scan-split" ref={box}>
      <button
        type="button"
        className={look}
        data-tour="scan"
        disabled={disabled}
        onClick={() => choose(false)}
      >
        {t('cleanup.scanNow')}
      </button>
      {(elevated || blocked) && (
        <button
          ref={toggle}
          type="button"
          data-tour="scan-menu"
          className={look}
          disabled={disabled}
          aria-expanded={open}
          aria-controls={id}
          aria-label={t('summary.moreScans')}
          onClick={() => setOpen(!open)}
        >
          <svg className="btn-icon" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M3.5 6 8 10.5 12.5 6" />
          </svg>
        </button>
      )}
      {open && (
        <div className="scan-menu" id={id}>
          <button type="button" onClick={() => choose(false)}>
            {t('cleanup.scanNow')}
            <small>{t('summary.scanNormalHint')}</small>
          </button>
          {elevated ? (
            <button type="button" onClick={() => choose(true)}>
              {t('summary.elevatedScan')}
              <small>{t('summary.elevatedScanHint')}</small>
            </button>
          ) : (
            <button type="button" aria-disabled="true" className="scan-menu-off">
              {t('summary.elevatedScan')}
              <small>{t('summary.elevatedBlockedHint')}</small>
            </button>
          )}
        </div>
      )}
    </div>
  );
}
