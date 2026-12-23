import { Loader } from '../../components/Loader';
import { useState } from 'react';

import { useApp } from '../../app/state';
import { ModalDialog } from '../../components/ModalDialog';
import { useI18n, type MessageKey } from '../../i18n';
import type { DriveDto, RecycleBinDto } from '../../ipc/types';
import { driveDisplayName } from '../../lib/drive-label';
import { untrustedLabel } from '../../lib/untrusted-text';
import type { BinOutcome } from './session';

const PROBLEM: Record<NonNullable<BinOutcome['problem']>, MessageKey> = {
  cancelled: 'cleanup.bin.cancelled',
  busy: 'cleanup.bin.busy',
  changed: 'cleanup.bin.changed',
  failed: 'cleanup.bin.failed',
};

/**
 * Vaciar la Papelera de un disco: la primera de las dos confirmaciones (REQ-012). La segunda es la
 * de Windows, y las dos nombran el disco.
 */
export function EmptyBinButton({ drive, primary = false }: { drive: DriveDto; primary?: boolean }) {
  const { api, state, cleanup } = useApp();
  const { t, bytes } = useI18n();
  const [asking, setAsking] = useState(false);
  // La cifra de la pregunta se lee al abrirla: la guardada puede ser de antes de limpiar.
  const [bin, setBin] = useState<RecycleBinDto | null>(null);
  const name = untrustedLabel(driveDisplayName(drive));
  const working = state.emptying === drive.letter;
  return (
    <>
      <button
        type="button"
        className={primary ? 'btn-primary' : undefined}
        data-tour="clean-bin"
        aria-busy={working || undefined}
        onClick={() => {
          if (state.emptying !== null) return;
          setBin(null);
          setAsking(true);
          api.getRecycleBin(drive.letter).then(setBin, () => undefined);
        }}
      >
        {t(working ? 'cleanup.bin.working' : 'cleanup.bin.empty')}
      </button>
      {asking && (
        <ModalDialog
          title={
            bin !== null
              ? t('cleanup.bin.titleSize', { drive: name, size: bytes(bin.bytes) })
              : t('cleanup.bin.title', { drive: name })
          }
          step={t('cleanup.bin.step')}
          onDismiss={() => setAsking(false)}
          actions={
            <>
              <button type="button" onClick={() => setAsking(false)}>
                {t('cleanup.cancel')}
              </button>
              <button
                type="button"
                className="btn-danger"
                onClick={() => {
                  setAsking(false);
                  cleanup.emptyBin(drive.letter);
                }}
              >
                {t('cleanup.bin.confirm')}
              </button>
            </>
          }
        >
          <p>{t('cleanup.bin.text')}</p>
          <p>{t('cleanup.bin.others')}</p>
        </ModalDialog>
      )}
    </>
  );
}

/** Lo que pasó con el último vaciado de este disco; nada si no hubo. */
export function BinMessage({ drive }: { drive: DriveDto }) {
  const { state } = useApp();
  const { t, bytes } = useI18n();
  const outcome = state.binOutcome?.letter === drive.letter ? state.binOutcome : null;
  // 0.4.1: mientras Windows vacía se ve que trabaja; con muchos archivos tarda minutos.
  if (state.emptying === drive.letter) {
    return (
      <div role="status" aria-busy="true" className="clean-note bin-working">
        <p>{t('cleanup.bin.workingText', { drive: untrustedLabel(driveDisplayName(drive)) })}</p>
        <Loader />
      </div>
    );
  }
  if (outcome === null) return null;
  if (outcome.problem !== undefined) {
    const quiet = outcome.problem === 'cancelled';
    return (
      <p
        role={quiet ? 'status' : 'alert'}
        className="clean-note"
        data-tone={quiet ? undefined : 'warn'}
      >
        {t(PROBLEM[outcome.problem])}
      </p>
    );
  }
  const { gain } = outcome.emptied!;
  return (
    <p role="status" className="clean-note" data-tone="ok">
      {gain.kind === 'measured' && gain.bytes > 0
        ? t('cleanup.bin.doneMeasured', { size: bytes(gain.bytes) })
        : t('cleanup.bin.done')}
    </p>
  );
}

/** Fila «Papelera» con su tamaño de ahora. No sale si el disco no tiene o no se pudo leer. */
export function RecycleBinSection({ drive }: { drive: DriveDto }) {
  const { state } = useApp();
  const { t, bytes } = useI18n();
  const bin = state.bins[drive.letter];
  const full = bin !== undefined && bin !== null && bin.items > 0;
  if (!full && state.binOutcome?.letter !== drive.letter) return null;
  return (
    <section className="clean-group" aria-labelledby="clean-bin-title">
      <div className="clean-group-head" data-plain="true">
        <h2 id="clean-bin-title">{t('cleanup.group.bin')}</h2>
        {full && <span className="num">{bytes(bin.bytes)}</span>}
        {full && <p>{t('cleanup.group.binText')}</p>}
      </div>
      {full && (
        <div className="clean-action-row">
          <p>{t('cleanup.bin.hint')}</p>
          <EmptyBinButton drive={drive} />
        </div>
      )}
      <BinMessage drive={drive} />
    </section>
  );
}
