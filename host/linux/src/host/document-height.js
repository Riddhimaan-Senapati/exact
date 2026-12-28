(() => {
  const { body, documentElement: root } = document;
  if (!body) return 1;
  const margin = node => parseFloat(getComputedStyle(node).marginBottom) || 0;
  const box = body.getBoundingClientRect();
  let bottom = box.top + Math.max(box.height, body.clientTop + body.scrollHeight) + margin(body);

  // An auto root encloses floats and collapsed margins. A viewport-sized
  // root would keep a short document as tall as the previous frame.
  const style = root.computedStyleMap?.();
  if (style && String(style.get("height")) === "auto" && !parseFloat(style.get("min-height"))) {
    bottom = Math.max(bottom, root.getBoundingClientRect().bottom + margin(root));
  }
  if (!box.height) {
    for (const child of body.children) {
      bottom = Math.max(bottom, child.getBoundingClientRect().bottom);
    }
  }
  return Math.max(1, Math.ceil(scrollY + bottom));
})()
