function scrollOffsets(node,attrs/*page{*/,adopting/*}else{*//*}page*/){
  const left=attrs.scrollLeft,top=attrs.scrollTop;
  if(left===undefined&&top===undefined)return;
  const previous=node._offsets;
  const x=left!==undefined&&left!==previous?.scrollLeft,y=top!==undefined&&top!==previous?.scrollTop;
  if(!x&&!y)return;
  /*page{*/adopting??=node.isConnected&&!previous;/*}else{*//*}page*/
  const offsets=node._offsets??={};
  if(x)offsets.scrollLeft=left;
  if(y)offsets.scrollTop=top;
  const place=()=>{
    if(!node.isConnected)return;
    const /*page{*/page=node.hasAttribute('data-exact-scroll-document')&&!node.closest('[data-route-modal]'),port=page?document.scrollingElement:node,/*}else{*/port=node,/*}page*/to={behavior:previous?'auto':'instant'};/*page{*/
    if(page&&(adopting&&(location.hash||performance.getEntriesByType('navigation')[0]?.type!=='navigate')||node.closest('[inert]')||!node.getClientRects().length))return;/*}else{*//*}page*/
    if(x&&port.scrollLeft!==offsets.scrollLeft)to.left=offsets.scrollLeft;
    if(y&&port.scrollTop!==offsets.scrollTop)to.top=offsets.scrollTop;
    if('left' in to||'top' in to)port.scrollTo(to);
  };
  if(node.isConnected){
    place();
    if(typeof gliding!=='undefined'&&gliding.size)requestAnimationFrame(place);
  }else queueMicrotask(place);
}
