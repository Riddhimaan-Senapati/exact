function scopeRetire(old,next){/*fast{*/if(!old){
  function addAll(s){
    for(const i of kinds)if(s[i]){
      const m=cacheRefs[i];
      for(const k of s[i])m.set(k,(m.get(k)||0)+1);
    }
    if(s.children)for(const c of s.children.values())addAll(c);
  }
  if(next)addAll(next);
  return;
}/*}else{*//*}fast*/const delta=counts();
function walk(a,b){
if(a===b)return;
for(const i of kinds){
  const x=a?.[i],y=b?.[i],m=delta[i];
  if(x)for(const k of x)if(!y?.has(k))m.set(k,(m.get(k)||0)-1);
  if(y)for(const k of y)if(!x?.has(k))m.set(k,(m.get(k)||0)+1);
}
if(a?.children)for(const [id,s]of a.children)walk(s,b?.children?.get(id));
if(b?.children)for(const [id,s]of b.children)if(!a?.children?.has(id))walk(null,s);
}
/*blur{*/for(const scope of cacheUndo?.via||[]){walk(old,scope);old=scope}/*}else{*//*}blur*/walk(old,next);
for(const i of kinds){
  const m=cacheRefs[i];
  for(const [k,n]of delta[i]){
    const c=(m.get(k)||0)+n;
    if(c)m.set(k,c);
    else{
      m.delete(k);
      /*locals{*/if(i==='locals'){routeLocals.delete(k);continue;}
      /*}else{*//*}locals*/(/*binding-only{*/bindingCache/*}else{*/i==='b'?bindingCache:/*derives{*/i==='d'?deriveCache:/*}else{*//*}derives*/regionCache/*}binding-only*/).delete(k);
      /*viewport{*/if(i==='b'&&k.startsWith('viewport-list:'))viewportForget(k);/*}else{*//*}viewport*/
    }
  }
}
}
