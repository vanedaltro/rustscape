// A model in the part of an address after `#`, which browsers never send.

/** No link opens a larger text than this. */
const LARGEST = 1 << 20;

async function through(bytes, stream, most = Infinity) {
  const reader = new Blob([bytes]).stream().pipeThrough(stream).getReader();
  const parts = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > most) throw new Error('too large');
    parts.push(value);
  }
  return new Uint8Array(await new Blob(parts).arrayBuffer());
}

/** Makes the text of a link, or fails if `unpack` would not read it. */
export async function pack(plan) {
  const own = new TextEncoder().encode(JSON.stringify(plan));
  if (own.length > LARGEST) throw new Error('too large');
  const bytes = await through(own, new CompressionStream('deflate-raw'));
  let text = '';
  for (const byte of bytes) text += String.fromCharCode(byte);
  return btoa(text).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
}

/** Reads what `pack` made, or fails. Nobody has checked a link. */
export async function unpack(text) {
  const bytes = Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (own) => own.charCodeAt(0));
  const plan = JSON.parse(new TextDecoder().decode(await through(bytes, new DecompressionStream('deflate-raw'), LARGEST)));
  const { text: model, stop, rtol = '1e-6', every = '', set = '', show = [], files, more } = plan;
  if ([model, stop, rtol, every, set].some((own) => typeof own !== 'string')) throw new Error('not a model');
  // Only the model editor has these: more files of the model, and more settings.
  const texts = (own) => own && typeof own === 'object' && !Array.isArray(own) && Object.values(own).every((one) => typeof one === 'string');
  if ([files, more].some((own) => own !== undefined && !texts(own))) throw new Error('not a model');
  const extra = { ...(files && { files }), ...(more && { more }) };
  return { text: model, stop, rtol, every, set, show: (Array.isArray(show) ? show : []).filter((own) => typeof own === 'string'), ...extra };
}
