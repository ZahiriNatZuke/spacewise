// Messages that may be published. The app already sends only fixed texts of the program, but the
// service cannot tell the app from anyone else, so only the known texts of the Rust runtime reach
// an issue (same list as `is_known_template` in src-tauri/src/reports/model.rs).

import { OMITTED_MESSAGE } from './validate.mjs';

const FIXED = new Set([
  'called `Option::unwrap()` on a `None` value',
  'already borrowed: BorrowMutError',
  'already mutably borrowed: BorrowError',
  'attempt to divide by zero',
  'attempt to calculate the remainder with a divisor of zero',
  'attempt to add with overflow',
  'attempt to subtract with overflow',
  'attempt to multiply with overflow',
  'attempt to negate with overflow',
  'attempt to shift left with overflow',
  'attempt to shift right with overflow',
  'assertion failed: mid <= self.len()',
  'explicit panic',
]);

const NUMERIC = [
  /^index out of bounds: the len is [0-9]{1,20} but the index is [0-9]{1,20}$/,
  /^range (start|end) index [0-9]{1,20} out of range for slice of length [0-9]{1,20}$/,
  /^slice index starts at [0-9]{1,20} but ends at [0-9]{1,20}$/,
  /^(removal|swap_remove) index \(is [0-9]{1,20}\) should be < len \(is [0-9]{1,20}\)$/,
  /^insertion index \(is [0-9]{1,20}\) should be <= len \(is [0-9]{1,20}\)$/,
];

/** The message when it is a known one, or the text that stands for an omitted message. */
export function publicMessage(message) {
  return FIXED.has(message) || NUMERIC.some((known) => known.test(message))
    ? message
    : OMITTED_MESSAGE;
}
