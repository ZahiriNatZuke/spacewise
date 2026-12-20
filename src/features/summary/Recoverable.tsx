import { useMemo } from 'react';

import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import type { CandidateDto, DriveDto } from '../../ipc/types';
import { BinMessage, EmptyBinButton } from '../cleanup/RecycleBin';
import { useAmount } from '../cleanup/parts';
import { groupOf, offered, Sizes } from '../cleanup/selection';

/** Lo que Spacewise puede limpiar, con la misma cuenta que Limpieza: lo que se rehace y lo demás. */
export function recoverable(items: readonly CandidateDto[], cleaned: readonly number[]) {
  const sizes = new Sizes(items, cleaned);
  const list = offered(items, cleaned, sizes);
  const recreate = list.filter((c) => groupOf(c, false) === 'recreate');
  const look = list.filter((c) => groupOf(c, false) === 'look');
  const first = sizes.total(recreate);
  // Lo que está dentro de lo primero no se suma otra vez.
  const tool = (some: readonly CandidateDto[]) => some.some((c) => c.method === 'command');
  return {
    first,
    second: Math.max(0, sizes.total([...recreate, ...look]) - first),
    firstUpTo: tool(recreate),
    secondUpTo: tool(look),
    /** Queda algo que solo se limpia con permisos de administrador. */
    admin: list.some((c) => !c.protected && c.actionability.kind === 'elevated'),
  };
}

/**
 * Cuánto se puede recuperar, en una línea y con la puerta a Limpieza (REQ-022). La lista está solo
 * allí (REQ-001).
 */
export function Recoverable({
  items,
  cleaned,
}: {
  items: readonly CandidateDto[];
  cleaned: readonly number[];
}) {
  const { setView } = useApp();
  const { t } = useI18n();
  const amount = useAmount();
  const { first, second, firstUpTo, secondUpTo, admin } = useMemo(
    () => recoverable(items, cleaned),
    [items, cleaned],
  );
  let headline = t(admin ? 'summary.recoverable.admin' : 'summary.recoverable.none');
  if (first > 0) headline = t('summary.recoverable.recreate', { size: amount(first, firstUpTo) });
  else if (second > 0)
    headline = t('summary.recoverable.onlyLook', { size: amount(second, secondUpTo) });
  return (
    <section className="recoverable" data-tour="summary-free" aria-labelledby="recoverable-title">
      <div>
        <h2 id="recoverable-title">{headline}</h2>
        {first > 0 && second > 0 && (
          <p>{t('summary.recoverable.look', { size: amount(second, secondUpTo) })}</p>
        )}
      </div>
      {(first + second > 0 || admin) && (
        <button type="button" className="btn-primary" onClick={() => setView('cleanup')}>
          {t('summary.recoverable.go')}
        </button>
      )}
    </section>
  );
}

/** La Papelera del disco con su tamaño de ahora, si tiene algo (REQ-012). */
export function BinLine({ drive }: { drive: DriveDto }) {
  const { state } = useApp();
  const { t, bytes } = useI18n();
  const bin = state.bins[drive.letter];
  const full = bin !== undefined && bin !== null && bin.items > 0;
  if (!full && state.binOutcome?.letter !== drive.letter) return null;
  return (
    <section className="recoverable" aria-label={t('cleanup.group.bin')}>
      <div>
        {full && <p>{t('summary.recoverable.bin', { size: bytes(bin.bytes) })}</p>}
        <BinMessage drive={drive} />
      </div>
      {full && <EmptyBinButton drive={drive} />}
    </section>
  );
}
