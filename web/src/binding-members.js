function scopeCovered(identity,old,version,members/*flat{*/,site,key/*}else{*//*}flat*/){if(!old)return old;const inputs=version(/*narrow{*//*flat{*/site,key,/*}else{*//*}flat*/true/*}else{*//*flat{*/site,key/*}else{*//*}flat*//*}narrow*/);
/*narrow{*/match:{
  const previous=old.memberInputs;
  let i=previous.length-inputs.length,changed=i!==0;
/*flat{*/  if(i<0)break match;
/*}else{*//*}flat*/  for(const v of inputs){
    const item=previous[i++];
    if(!cacheEqual(v,item))break match;
    changed||=v!==item;
  }
  if(changed){
    cacheUndo?.push([Object.assign,old,{memberInputs:previous}]);
    old.memberInputs=inputs;
  }
  return old;
}
/*}else{*/if(/*flat{*/shapeSameInputs(inputs,old.memberInputs)/*}else{*/cacheEqual(inputs,old.memberInputs)/*}flat*/)return old;/*}narrow*/const next=members(/*flat{*/site,key/*}else{*//*}flat*/),live=new Set(next),removed=old.members.filter(key=>!live.has(key));const entry={...old,memberInputs:inputs,members:next,invalid:old.invalid||removed.length>0,scope:removed.length&&old.scope?scopePrune(old.scope,removed):old.scope};regionCache.set(identity,entry);return entry;}
function scopePrune(scope,removed){/*locals{*/const paths=new Set(),locals=new Set(),path=k=>k.slice(k.indexOf('|')+1),owner=k=>k.slice(k.indexOf(',')+1,-1);for(const k of removed)(k.startsWith('p')?paths:locals).add(path(k));const cache=new Set(paths);for(const k of locals)cache.add(owner(k));/*}else{*/
const paths=new Set(),path=k=>k.slice(k.indexOf('|')+1);
for(const k of removed)paths.add(path(k));
/*}locals*/function within(k,set){while(!set.has(k)){const i=k.lastIndexOf('],');if(i<0)return;k=k.slice(0,i+1)+']';}return true;}
const rows=new Map();
function prune(a){
const b=scopeNew();
let changed=false;
/*locals{*/if(a.locals)for(const k of a.locals)if(locals.has(k)||within(owner(k),paths))changed=true;else(b.locals??=new Set()).add(k);
/*}else{*//*}locals*/if(a.entries)for(const k of a.entries){
const p=path(path(k));
if(!rows.has(p))rows.set(p,within(p,/*locals{*/cache/*}else{*/paths/*}locals*/));
if(rows.get(p))changed=true;else(b.entries??=new Set()).add(k);
}
if(a.children)for(const [id,child]of a.children){
if(within(path(id),paths)){changed=true;continue;}
const kept=prune(child);
(b.children??=new Map()).set(id,kept);
if(kept!==child){changed=true;/*viewport-members{*/const entry=regionCache.get(id);if(entry)regionCache.set(id,{...entry,scope:kept,invalid:true});else{b.entries?.delete('b|'+id);if(viewportRegions.has(id)){bindingCache.delete(id);viewportForget(id);}}/*}else{*/if(id.startsWith('n'))b.entries?.delete('b|'+id);else{const entry=regionCache.get(id);if(entry)regionCache.set(id,{...entry,scope:kept,invalid:true});}/*}viewport-members*/}
}
return changed?b:a;
}
return prune(scope);}