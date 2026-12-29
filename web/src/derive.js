const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
function derived(id,key,inputs,compute){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;/*pairs{*/return deriveResult(identity,old,inputs,compute());}
function derivePair(identity,compute,a,b){
  /*scoped{*/scopeUse('d',identity);
  /*}else{*//*}scoped*/const old=deriveCache.get(identity);
  if(old&&cacheEqual(old.inputs[0],a)&&cacheEqual(old.inputs[1],b)){
    old.inputs[0]=a;
    old.inputs[1]=b;
    return old.value;
  }
  return deriveResult(identity,old,[a,b],compute(''));
}
function deriveResult(identity,old,inputs,next){const /*}else{*/const next=compute(),/*}pairs*/value=old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
