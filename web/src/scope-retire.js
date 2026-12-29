function scopeRetire(old,next){/*groups{*/
const counts=[];
function diffRoots(a,b){
  if(a===b)return;
  const n=Math.max(a?.length||0,b?.length||0);
  for(let i=0;i<n;i++){
    const next=b?.[i];
    for(let bits=a?.[i]^next;bits;bits&=bits-1){
      const bit=bits&-bits,id=32*i+31-Math.clz32(bit);
      counts[id]=(counts[id]||0)+(bit&next?1:-1);
    }
  }
}
function flushRoots(m){
  counts.forEach((n,id)=>{
    const k='d|'+id+'|';
    m.set(k,(m.get(k)||0)+n);
  });
}
/*}else{*//*}groups*//*fast{*/if(!old){
  function addAll(s){
    /*groups{*/diffRoots(null,s.roots);/*}else{*//*}groups*/
    if(s.locals)for(const k of s.locals)scopeRefs.set(k,(scopeRefs.get(k)||0)+1);
    if(s.entries)for(const k of s.entries)cacheRefs.set(k,(cacheRefs.get(k)||0)+1);
    if(s.children)for(const c of s.children.values())addAll(c);
  }
  if(next)addAll(next);/*groups{*/
  flushRoots(cacheRefs);/*}else{*//*}groups*/
  return;
}/*}else{*//*}fast*/const /*locals{*/locals=new Map(),/*}else{*//*}locals*/entries=new Map();
function diff(a,b,m){
if(a)for(const k of a)if(!b?.has(k))m.set(k,(m.get(k)||0)-1);
if(b)for(const k of b)if(!a?.has(k))m.set(k,(m.get(k)||0)+1);
}
function walk(a,b){
if(a===b)return;
/*groups{*/diffRoots(a?.roots,b?.roots);/*}else{*//*}groups*/
/*locals{*/diff(a?.locals,b?.locals,locals);
/*}else{*//*}locals*/diff(a?.entries,b?.entries,entries);
if(a?.children)for(const [id,s]of a.children)walk(s,b?.children?.get(id));
if(b?.children)for(const [id,s]of b.children)if(!a?.children?.has(id))walk(null,s);
}
/*blur{*/for(const scope of cacheUndo?.via||[]){walk(old,scope);old=scope}/*}else{*//*}blur*/walk(old,next);
/*locals{*/for(const [k,n]of locals){const c=(scopeRefs.get(k)||0)+n;if(c)scopeRefs.set(k,c);else{scopeRefs.delete(k);routeLocals.delete(k);}}
/*}else{*//*}locals*//*groups{*/flushRoots(entries);
/*}else{*//*}groups*/for(const [k,n]of entries){const c=(cacheRefs.get(k)||0)+n;if(c)cacheRefs.set(k,c);else{cacheRefs.delete(k);/*binding-only{*/bindingCache/*}else{*/(k[0]==='b'?bindingCache:k[0]==='r'?regionCache:deriveCache)/*}binding-only*/.delete(k.slice(2));/*viewport{*/if(k.startsWith('b|viewport-list:'))viewportForget(k.slice(2));/*}else{*//*}viewport*/}}
}
