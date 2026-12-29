const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
function derived(id,key,inputs,compute/*steps{*/,run/*}else{*//*}steps*/){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);if(old&&inputs.length===old.inputs.length&&inputs.every((v,i)=>cacheEqual(v,old.inputs[i])))/*steps{*/{
  if(run)run.steps=old.steps;
  return old.value;
}/*}else{*/return old.value;/*}steps*/const next=/*steps{*/run?run(compute):/*}else{*//*}steps*/compute(),value=old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value/*steps{*/,steps:run?.steps/*}else{*//*}steps*/});return value;}
