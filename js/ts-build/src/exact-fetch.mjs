import { fetch as request, readBody } from "exact:http"

export async function fetch(url, options = {}) {
  if (typeof readBody !== "function") throw new TypeError("Call exact:fetch in a dataActor source")
  const signal = options.signal
  signal?.throwIfAborted()
  let head = request(url, options, true, !!signal)
  let locked = false
  let closed = false
  let pending

  function abort() {
    if (signal.aborted) {
      signal.removeEventListener("abort", abort)
      readBody(head, true)
    }
  }

  try {
    // An option getter may have stopped the request.
    if (signal?.aborted) abort()
    else signal?.addEventListener("abort", abort)
    head = await head
    signal?.throwIfAborted()
  } catch (error) {
    await cancel()
    signal?.throwIfAborted()
    throw error
  }

  function close() {
    closed = true
    signal?.removeEventListener("abort", abort)
  }

  async function cancel() {
    if (!closed) {
      close()
      readBody(head, true)
    }
  }

  async function pull() {
    if (!closed) {
      try {
        signal?.throwIfAborted()
        const bytes = await readBody(head)
        signal?.throwIfAborted()
        if (!closed && bytes) return { done: false, value: new Uint8Array(bytes) }
        close()
      } catch (e) {
        await cancel()
        throw e
      }
    }
    return { done: true, value: undefined }
  }

  function getReader() {
    if (locked) throw new TypeError("Response body already has a reader")
    locked = true
    return {
      read() {
        pending = pending ? pending.then(pull) : pull()
        return pending
      },
      cancel
    }
  }

  const body = {
    getReader,
    async cancel() {
      if (locked) throw new TypeError("Cancel through the reader")
      await cancel()
    },
    [Symbol.asyncIterator]() {
      const reader = getReader()
      return {
        next: reader.read,
        async return() {
          await cancel()
          return { done: true, value: undefined }
        }
      }
    }
  }
  return Object.freeze({ ...head, body })
}
