/*templates{*/let maskGeneration = 0;
/*}else{*//*}templates*/function retryMasks() {
  const icons = r.querySelectorAll('svg[mask^="url(/assets/"]');
  if (!icons.length) return;
  const masks = Array.from(icons, icon => {
    const mask = icon.getAttribute('mask');
    icon.removeAttribute('mask');
    return mask;
  });
  // WebKit can coalesce both writes and keep the failed mask. Resolve styles once.
  getComputedStyle(icons[0]).maskImage;
  icons.forEach((icon, i) => icon.setAttribute('mask', masks[i]));
  /*templates{*/const generation = ++maskGeneration;
  for (const icon of icons) {
    const image = icon.querySelector('image');
    const source = image?.getAttributeNode('href'), href = source?.value;
    if (!href?.startsWith('/assets/')) continue;
    image.decode().catch(() => {
      if (generation !== maskGeneration || !r.contains(image) || source.ownerElement !== image || source.value !== href) return;
      // Firefox needs the original asset attribute detached before a retry.
      image.removeAttributeNode(source);
      image.setAttributeNode(source);
    });
  }
  /*}else{*//*}templates*/}
addEventListener('online', retryMasks);
r.addEventListener('exact-retire', () => {
  removeEventListener('online', retryMasks);
  /*templates{*/maskGeneration++;
  /*}else{*//*}templates*/}, {once:true});
