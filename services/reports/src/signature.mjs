// Grouping signature: SHA-256 (hex) of kind, place and message with numbers normalised.
// The parts go through JSON.stringify so the separator cannot be forged by the content.

export async function signatureOf(report) {
  const message = report.message.replace(/[0-9]+/g, 'N');
  const data = new TextEncoder().encode(JSON.stringify([report.kind, report.place, message]));
  const digest = await crypto.subtle.digest('SHA-256', data);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('');
}
