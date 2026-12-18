import { readTime } from '../../lib/time';
import type {
  BrakeDto,
  ScheduleDto,
  ScheduledDto,
  ScheduledInput,
  TaskMode,
  Weekday,
} from '../../ipc/types';

export const GIB = 1024 ** 3;

export const WEEKDAYS: readonly Weekday[] = [
  'monday',
  'tuesday',
  'wednesday',
  'thursday',
  'friday',
  'saturday',
  'sunday',
];

/** Freno por defecto (REQ-068): 3 veces la mediana, más de 1 GiB, últimas 5 ejecuciones, activado. */
export const DEFAULT_BRAKE: BrakeDto = { enabled: true, factor: 3, min_bytes: GIB, runs: 5 };

/** Lo que edita el formulario. Los números se guardan como texto para no pisar lo que se escribe. */
export interface FormValues {
  frequency: 'daily' | 'weekly';
  days: Weekday[];
  time: string;
  mode: TaskMode;
  rules: string[];
  brakeEnabled: boolean;
  factor: string;
  minGib: string;
  runs: string;
}

export const DEFAULT_FORM: FormValues = {
  frequency: 'daily',
  days: ['monday'],
  time: '12:00',
  mode: 'scan_only',
  rules: [],
  brakeEnabled: DEFAULT_BRAKE.enabled,
  factor: String(DEFAULT_BRAKE.factor),
  minGib: String(DEFAULT_BRAKE.min_bytes / GIB),
  runs: String(DEFAULT_BRAKE.runs),
};

const pad = (n: number) => String(n).padStart(2, '0');

export function formFromTask(task: ScheduledDto): FormValues {
  const schedule = task.schedule;
  return {
    frequency: schedule?.kind === 'weekly' ? 'weekly' : 'daily',
    days: schedule?.kind === 'weekly' ? [...schedule.days] : DEFAULT_FORM.days,
    time: schedule ? `${pad(schedule.hour)}:${pad(schedule.minute)}` : DEFAULT_FORM.time,
    mode: task.mode,
    rules: [...task.rules],
    brakeEnabled: task.brake.enabled,
    factor: String(task.brake.factor),
    minGib: String(task.brake.min_bytes / GIB),
    runs: String(task.brake.runs),
  };
}

export type FormProblem = 'time' | 'days' | 'factor' | 'minGib' | 'runs' | 'rules';

function whole(text: string, min: number, max: number): number | null {
  if (!/^\d{1,6}$/.test(text.trim())) return null;
  const n = Number(text);
  return n >= min && n <= max ? n : null;
}

function decimal(text: string): number | null {
  if (!/^\d{1,6}([.,]\d{1,3})?$/.test(text.trim())) return null;
  return Number(text.trim().replace(',', '.'));
}

export function parseTime(text: string): { hour: number; minute: number } | null {
  // Con Enter se guarda sin salir del campo: vale lo mismo que al salir («830» es 8:30).
  const total = readTime(text);
  return total === null ? null : { hour: Math.floor(total / 60), minute: total % 60 };
}

/** Valida el formulario y arma lo que se envía; el backend vuelve a validar todo. */
export function buildInput(
  form: FormValues,
  drive: string,
  previewBytes: Record<string, number>,
): { input: ScheduledInput } | { problems: FormProblem[] } {
  const problems: FormProblem[] = [];
  const time = parseTime(form.time);
  if (time === null) problems.push('time');
  if (form.frequency === 'weekly' && form.days.length === 0) problems.push('days');
  if (form.mode === 'clean' && form.rules.length === 0) problems.push('rules');
  const factor = whole(form.factor, 1, 1000);
  const minGib = decimal(form.minGib);
  const runs = whole(form.runs, 1, 50);
  if (form.brakeEnabled) {
    if (factor === null) problems.push('factor');
    if (minGib === null) problems.push('minGib');
    if (runs === null) problems.push('runs');
  }
  if (problems.length > 0 || time === null) return { problems };
  const schedule: ScheduleDto =
    form.frequency === 'weekly'
      ? { kind: 'weekly', days: WEEKDAYS.filter((d) => form.days.includes(d)), ...time }
      : { kind: 'daily', ...time };
  const brake: BrakeDto = {
    enabled: form.brakeEnabled,
    factor: factor ?? DEFAULT_BRAKE.factor,
    min_bytes: minGib === null ? DEFAULT_BRAKE.min_bytes : Math.round(minGib * GIB),
    runs: runs ?? DEFAULT_BRAKE.runs,
  };
  const preview: Record<string, number> = {};
  for (const rule of form.rules) {
    const bytes = previewBytes[rule];
    if (bytes !== undefined) preview[rule] = bytes;
  }
  return {
    input: {
      drive,
      mode: form.mode,
      rules: [...form.rules],
      brake,
      preview_bytes: preview,
      schedule,
    },
  };
}

const JS_DAY: Record<Weekday, number> = {
  sunday: 0,
  monday: 1,
  tuesday: 2,
  wednesday: 3,
  thursday: 4,
  friday: 5,
  saturday: 6,
};

/** Próxima ejecución en hora local; el IPC no la da, se calcula con la frecuencia y la hora. */
export function nextRun(schedule: ScheduleDto, now: Date): Date {
  const days =
    schedule.kind === 'weekly' ? schedule.days.map((d) => JS_DAY[d]) : [0, 1, 2, 3, 4, 5, 6];
  for (let offset = 0; offset <= 7; offset += 1) {
    const candidate = new Date(now);
    candidate.setDate(now.getDate() + offset);
    candidate.setHours(schedule.hour, schedule.minute, 0, 0);
    if (days.includes(candidate.getDay()) && candidate.getTime() > now.getTime()) return candidate;
  }
  return now;
}
