const /*groups{*/rootKeys=[],/*}else{*//*}groups*/deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
function derived(id,key,inputs,compute){/*groups{*/
  const root=key===''&&id<1024,identity=root?(rootKeys[id]??=id+'|'):id+'|'+key;
  if(root)(routeSeen.roots??=[])[id>>>5]|=1<<id;
  else scopeUse('d',identity);
  const /*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*//*}groups*/old=deriveCache.get(identity);if(old&&inputs.length===old.inputs.length&&inputs.every((v,i)=>cacheEqual(v,old.inputs[i])))return old.value;const next=compute(),value=old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
