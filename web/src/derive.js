const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
function derived(key,inputs,compute){const old=deriveCache.get(key);/*scoped{*/scopeUse(key);/*}else{*//*}scoped*/if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(key,{inputs,value});return value;}
