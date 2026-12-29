let $roots;
function $readRoot(id, read, replay) {
  if (!$roots) return read('');
  const entry = $roots.get(id);
  if (!entry) {
    const value = read('');
    $roots.set(id, {scope: routeSeen, value});
    return value;
  }
  if (entry.scope !== routeSeen) {
    replay?.();
    scopeUse('d', id + '|');
    entry.scope = routeSeen;
  }
  return entry.value;
}
