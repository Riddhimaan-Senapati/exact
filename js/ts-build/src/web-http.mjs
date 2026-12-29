import { __exactStoredFile as storedFile } from './__exact_storage.mjs';

const { origins, prefixes } = __EXACT_UPLOAD_GRANTS__;

export function checkOrigin(url) {
  if (!['http:', 'https:'].includes(url.protocol) ||
      !origins.some(origin => url.origin === (origin === 'self' ? location.origin : origin))) {
    throw Object.assign(new TypeError('Grant net.fetch for ' + url.origin), {refused: true});
  }
  return url;
}

export function checkHeaders(headers) {
  const fields = new Headers(headers);
  if (fields.has('content-length')) throw new TypeError('The browser sets Content-Length');
  return fields;
}

/** The bytes of a stored file that `exactBodyFrom` names. The browser reads them while it sends them. */
export async function filePart(method, exactBodyFrom) {
  if (method === 'GET' || method === 'HEAD') throw new TypeError(method + ' cannot send exactBodyFrom');
  const {path, start = 0, end} = typeof exactBodyFrom === 'string' ? {path: exactBodyFrom} : exactBodyFrom ?? {};
  for (const [name, value] of [['start', start], ['end', end]]) {
    if (value !== undefined && (!Number.isSafeInteger(value) || value < 0)) {
      throw new TypeError(`exactBodyFrom: ${name} must be a whole number of bytes`);
    }
  }
  if (end !== undefined && end < start) {
    throw new RangeError(`exactBodyFrom: start ${start} is after end ${end}`);
  }
  if (typeof path !== 'string' || !prefixes.some(prefix => path === prefix || path.startsWith(prefix + '/'))) {
    throw new TypeError('Grant fs.read for the exactBodyFrom path');
  }
  const file = await storedFile(path);
  // Databases written before Blob support hold ArrayBuffers.
  const blob = file instanceof Blob ? file : new Blob([file]);
  const stop = end === undefined ? blob.size : end;
  if (stop < start || stop > blob.size) {
    throw new RangeError(`exactBodyFrom: ${path} has ${blob.size} bytes, not the bytes from ${start} to ${stop}`);
  }
  return blob.slice(start, stop);
}

export async function send(target, init) {
  const response = await globalThis.fetch(target, {
    ...init, credentials: 'omit',
    /*login*/signal: __exactLogin.signal,/*login*/
  });
  /*login*/__exactLogin.signal.throwIfAborted();/*login*/
  checkOrigin(new URL(response.url));
  return response;
}

export async function fetch(url, {method = 'GET', headers, exactBodyFrom, body, exactBodyTo} = {}) {
  const target = checkOrigin(new URL(url, location.href));
  method = method.toUpperCase();
  if (body !== undefined || exactBodyTo !== undefined) {
    throw new TypeError('Use exactBodyFrom alone for a web upload');
  }
  const fields = checkHeaders(headers);
  return send(target, {method, headers: fields, body: await filePart(method, exactBodyFrom)});
}
