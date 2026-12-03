import type { IpcApi } from './types';

/**
 * Envoltorio solo para pruebas de navegador (T34, REQ-056): devuelve los mismos datos del
 * simulador pero con nombres y rutas hostiles (HTML, plantillas, bidi, control, muy largos).
 * Nada de esto se usa fuera de `pnpm dev` con `?hostile=1`.
 */
const cp = (...codes: number[]) => String.fromCodePoint(...codes);

export const HOSTILE_NAMES: readonly string[] = [
  '<img src=x onerror="window.__pwned=1">',
  '<script>window.__pwned=1</script>',
  "{{constructor.constructor('window.__pwned=1')()}} ${window.__pwned=1} %s %n",
  `informe${cp(0x202e)}fdp.exe`,
  `ctl${cp(0x07)}${cp(0x1b)}[31m${cp(0x00)}${cp(0x0a)}${cp(0x0d)}fin${cp(0x2028)}${cp(0x2029)}`,
  `${'x'.repeat(300)}`,
  `z${cp(0x0300, 0x0301, 0x0302, 0x0303)}a${cp(0x200d, 0x200b, 0xfeff, 0x2066, 0x2067, 0x2069)}l${cp(0x1f468, 0x200d, 0x1f4bb)}go`,
  'javascript:window.__pwned=1',
];

const TREE_NAME = /^(?:carpeta|archivo)-0([0-7])$/;
const USER_ROOT = ['C:', 'Users', 'usuario', ''].join(String.fromCodePoint(0x5c));

function hostilize(value: unknown, key: string | null, seen: Map<string, number>): unknown {
  if (typeof value === 'string' && key !== null) {
    if (key === 'name') {
      const match = TREE_NAME.exec(value);
      if (match?.[1] !== undefined) return HOSTILE_NAMES[Number(match[1])];
    }
    if (
      key === 'path' ||
      key === 'name_es' ||
      key === 'name_en' ||
      key === 'loss_es' ||
      key === 'loss_en'
    ) {
      const n = seen.get(value) ?? seen.size;
      seen.set(value, n);
      const bad = HOSTILE_NAMES[n % HOSTILE_NAMES.length] ?? '';
      return key === 'path' ? `${USER_ROOT}${bad}` : bad;
    }
    return value;
  }
  if (Array.isArray(value)) return value.map((item) => hostilize(item, null, seen));
  if (value !== null && typeof value === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value)) out[k] = hostilize(v, k, seen);
    return out;
  }
  return value;
}

export function hostileApi(api: IpcApi): IpcApi {
  const seen = new Map<string, number>();
  const wrapped: Record<string, unknown> = {};
  for (const [name, fn] of Object.entries(api)) {
    wrapped[name] = (...args: unknown[]) =>
      Promise.resolve((fn as (...a: unknown[]) => unknown)(...args)).then((result) =>
        hostilize(result, null, seen),
      );
  }
  return wrapped as unknown as IpcApi;
}
