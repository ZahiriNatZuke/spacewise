import { useState } from 'react';

import { useI18n } from '../../i18n';
import type { DisabledRuleDto, IpcApi } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';

/** Marcadores que el usuario puede elegir a mano (REQ-020), en el orden en que se avisan. */
const KNOWN = ['SteamLibrary', 'Projects'] as const;
type Known = (typeof KNOWN)[number];

type Outcome = 'saved' | 'cancelled' | { error: string };

/**
 * Reglas desactivadas porque no se encontró una carpeta de una herramienta que sí está instalada
 * (el backend no avisa de las que no lo están): dice qué falta y deja elegirla con el diálogo
 * nativo de carpeta. La ruta no pasa por la interfaz: Rust la guarda en los ajustes (REQ-057).
 */
export function MissingFolders({
  api,
  disabled,
}: {
  api: IpcApi;
  disabled: readonly DisabledRuleDto[];
}) {
  const { t } = useI18n();
  const [outcome, setOutcome] = useState<Partial<Record<Known, Outcome>>>({});
  const [busy, setBusy] = useState<Known | null>(null);
  const missing = KNOWN.filter((m) => disabled.some((d) => d.marker === m));
  if (missing.length === 0) return null;

  const choose = (marker: Known) => {
    setBusy(marker);
    void (async () => {
      let result: Outcome;
      try {
        const picked = await api.pickMarkerFolder(marker);
        result = picked.picked ? 'saved' : 'cancelled';
      } catch (e) {
        result = { error: e instanceof Error ? e.message : String(e) };
      }
      setOutcome((prev) => ({ ...prev, [marker]: result }));
      setBusy(null);
    })();
  };

  return (
    <section className="missing-folders" aria-label={t('cleanup.missing.region')}>
      {missing.map((marker) => {
        const done = outcome[marker];
        return (
          <div key={marker} className="missing-folder" data-marker={marker}>
            <p>{t(`cleanup.missing.${marker}`)}</p>
            <div className="missing-folder-actions">
              {done !== 'saved' && (
                <button type="button" disabled={busy !== null} onClick={() => choose(marker)}>
                  {t('cleanup.missing.choose')}
                </button>
              )}
              {done === 'saved' && <span role="status">{t('cleanup.missing.saved')}</span>}
              {done === 'cancelled' && <span role="status">{t('cleanup.missing.cancelled')}</span>}
              {typeof done === 'object' && (
                <span role="alert">
                  <UntrustedText value={t('cleanup.missing.error', { reason: done.error })} />
                </span>
              )}
            </div>
          </div>
        );
      })}
    </section>
  );
}
