const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
function derived(id,key,inputs,compute){/*rows{*/
let row=deriveCache;
if(key?.[0]==='['){
  row=deriveCache.get(key);
  if(!row)deriveCache.set(key,row=cacheTrack(new Map()));
}
const identity=row===deriveCache?id+'|'+key:id,old=row.get(identity);
const entry=row===deriveCache?'d|'+identity:old?.entry??{key,id,row};
(routeSeen.entries??=new Set()).add(entry);
/*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);/*}rows*/if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=old&&cacheEqual(old.value,next)?old.value:next;/*rows{*/row.set(identity,{inputs,value,entry});/*}else{*/deriveCache.set(identity,{inputs,value});/*}rows*/return value;}
