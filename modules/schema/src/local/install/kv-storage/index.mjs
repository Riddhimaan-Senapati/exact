const PREFIX = "exact:kv:";

export function implementation(_context, host = globalThis) {
  const sessionValues = new Map();
  const persistentStore = () => host.localStorage;
  return {
    async getItem({ key, persistent }) {
      if (!persistent) return sessionValues.has(key) ? sessionValues.get(key) : null;
      const v = persistentStore().getItem(PREFIX + key);
      return v === null ? null : v;
    },
    async setItem({ key, value, persistent }) {
      if (!persistent) {
        sessionValues.set(key, value);
        return true;
      }
      persistentStore().setItem(PREFIX + key, value);
      return true;
    },
    async removeItem({ key, persistent }) {
      if (!persistent) return sessionValues.delete(key);
      const store = persistentStore();
      const full = PREFIX + key;
      if (store.getItem(full) === null) return false;
      store.removeItem(full);
      return true;
    },
    async listKeys({ prefix, persistent }) {
      if (!persistent) {
        return Array.from(sessionValues.keys()).filter(k => k.startsWith(prefix)).sort();
      }
      const store = persistentStore();
      const out = [];
      for (let i = 0; i < store.length; i++) {
        const k = store.key(i);
        if (k && k.startsWith(PREFIX)) {
          const key = k.slice(PREFIX.length);
          if (key.startsWith(prefix)) out.push(key);
        }
      }
      return out.sort();
    },
    destroy() {
      sessionValues.clear();
    },
  };
}
