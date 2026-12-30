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
    if (!image) continue;
    const href = image.getAttribute('href');
    image.decode().catch(() => {
      if (generation !== maskGeneration || !r.contains(image) || image.getAttribute('href') !== href) return;
      // Firefox ignores a write of the same URL.
      image.removeAttribute('href');
      image.setAttribute('href', href);
    });
  }
  /*}else{*//*}templates*/}
addEventListener('online', retryMasks);
r.addEventListener('exact-retire', () => {
  removeEventListener('online', retryMasks);
  /*templates{*/maskGeneration++;
  /*}else{*//*}templates*/}, {once:true});
