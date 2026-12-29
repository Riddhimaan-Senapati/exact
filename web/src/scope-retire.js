function scopeRetire(old,next){/*fast{*/if(!old){
  function addAll(s){
    if(s.locals)for(const k of s.locals)scopeRefs.set(k,(scopeRefs.get(k)||0)+1);
    if(s.entries)for(const k of s.entries)cacheRefs.set(k,(cacheRefs.get(k)||0)+1);
    if(s.children)for(const c of s.children.values())addAll(c);
  }
  if(next)addAll(next);
  return;
}/*}else{*//*}fast*/const /*locals{*/locals=new Map(),/*}else{*//*}locals*/entries=new Map();
function diff(a,b,m){
let left=b?.size;
if(a)for(const k of a){
  if(b?.has(k))left--;
  else m.set(k,(m.get(k)||0)-1);
}
if(left)for(const k of b)if(!a?.has(k))m.set(k,(m.get(k)||0)+1);
}
function walk(a,b){
if(a===b)return;
/*locals{*/diff(a?.locals,b?.locals,locals);
/*}else{*//*}locals*/diff(a?.entries,b?.entries,entries);
a=a?.children;
b=b?.children;
let left=b?.size;
if(a)for(const [id,s]of a){
  const t=b?.get(id);
  if(t)left--;
  walk(s,t);
}
if(left)for(const [id,s]of b)if(!a?.has(id))walk(null,s);
}
/*blur{*/for(const scope of cacheUndo?.via||[]){walk(old,scope);old=scope}/*}else{*//*}blur*/walk(old,next);
/*locals{*/for(const [k,n]of locals){const c=(scopeRefs.get(k)||0)+n;if(c)scopeRefs.set(k,c);else{scopeRefs.delete(k);routeLocals.delete(k);}}
/*}else{*//*}locals*/for(const [k,n]of entries){const c=(cacheRefs.get(k)||0)+n;if(c)cacheRefs.set(k,c);else{cacheRefs.delete(k);/*binding-only{*/bindingCache/*}else{*/(k[0]==='b'?bindingCache:k[0]==='r'?regionCache:deriveCache)/*}binding-only*/.delete(k.slice(2));/*viewport{*/if(k.startsWith('b|viewport-list:'))viewportForget(k.slice(2));/*}else{*//*}viewport*/}}
}
