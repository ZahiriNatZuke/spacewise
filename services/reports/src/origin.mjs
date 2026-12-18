/**
 * The key of the rate limiter: the address, or the first 64 bits of an IPv6 one, because a single
 * connection usually owns all the addresses under them.
 */
export function originKey(address) {
  if (!address.includes(':')) return address;
  const [head, tail] = address.split('::');
  const left = head === '' ? [] : head.split(':');
  const right = tail === undefined || tail === '' ? [] : tail.split(':');
  const zeros = tail === undefined ? 0 : Math.max(0, 8 - left.length - right.length);
  const groups = [...left, ...Array(zeros).fill('0'), ...right].slice(0, 4);
  return `${groups.map((g) => g.replace(/^0+(?=.)/, '').toLowerCase()).join(':')}::/64`;
}
