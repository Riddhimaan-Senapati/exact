function blurActive(id){
  if(id===undefined)r._routeFallback?.(true);
  const doc=r.ownerDocument,node=doc.activeElement;
  if(node&&node!==doc.body&&r.contains(node)&&(id===undefined||node.id===id))node.blur?.();
}
