import type { LinkId } from '../../ipc/types';

/** The pages outside the guide it links to; any other address is painted as plain text. */
export function externalLink(href: string): LinkId | null {
  const page = /^(?:\.\.\/)?(privacy|signing|SECURITY)(\.es)?(?:\.en)?\.md(?:#.*)?$/.exec(href);
  if (page !== null) {
    const name = (page[1] ?? '').toLowerCase() as 'privacy' | 'signing' | 'security';
    return `${name}_${page[2] === undefined ? 'en' : 'es'}`;
  }
  if (href === 'https://github.com/ZahiriNatZuke/spacewise/issues') return 'repo';
  return null;
}
