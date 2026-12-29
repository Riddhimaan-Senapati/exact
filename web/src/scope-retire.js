function scopeRetire(old,next){
const /*locals{*/locals=[],/*}else{*//*}locals*/entries=[];
function diff(a,b,m,removed){
/*fast{*/const it=b?.values();
let key=it?.next().value;
if(a)for(const k of a){
  if(k===key)key=it.next().value;
  else if(!b?.has(k))removed.push(k);
}
for(;key!=null;key=it.next().value)if(!a?.has(key))m.set(key,(m.get(key)||0)+1);
/*}else{*/if(b)for(const k of b)if(!a?.has(k))m.set(k,(m.get(k)||0)+1);
if(a)for(const k of a)if(!b?.has(k))removed.push(k);
/*}fast*/}
function walk(a,b){
if(a===b)return;
/*locals{*/diff(a?.locals,b?.locals,scopeRefs,locals);
/*}else{*//*}locals*/diff(a?.entries,b?.entries,cacheRefs,entries);
/*fast{*/a=a?.children;
b=b?.children;
let left=b?.size;
if(a)for(const [id,s]of a){
  const t=b?.get(id);
  if(t)left--;
  walk(s,t);
}
if(left)for(const [id,s]of b)if(!a?.has(id))walk(null,s);/*}else{*/if(a?.children)for(const [id,s]of a.children)walk(s,b?.children?.get(id));
if(b?.children)for(const [id,s]of b.children)if(!a?.children?.has(id))walk(null,s);/*}fast*/
}
/*blur{*//*fast{*/if(old)/*}else{*//*}fast*/for(const scope of cacheUndo?.via||[]){walk(old,scope);old=scope}/*}else{*//*}blur*/walk(old,next);
/*locals{*/for(const k of locals){const n=scopeRefs.get(k)-1;if(n)scopeRefs.set(k,n);else{scopeRefs.delete(k);routeLocals.delete(k);}}
/*}else{*//*}locals*/for(const k of entries){const n=cacheRefs.get(k)-1;if(n)cacheRefs.set(k,n);else{cacheRefs.delete(k);/*binding-only{*/bindingCache/*}else{*/(k[0]==='b'?bindingCache:k[0]==='r'?regionCache:deriveCache)/*}binding-only*/.delete(k.slice(2));/*viewport{*/if(k.startsWith('b|viewport-list:'))viewportForget(k.slice(2));/*}else{*//*}viewport*/}}
}
