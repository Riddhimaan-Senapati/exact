/*rows{*/const deriveRows=cacheTrack(new Map()),deriveCache={
 get(identity){
  const i=identity.indexOf('|');
  return deriveRows.get(identity.slice(i+1))?.get(+identity.slice(0,i))
 },
 clear(){deriveRows.clear()},
 delete(identity){
  const i=identity.indexOf('|'),key=identity.slice(i+1),row=deriveRows.get(key);
  if(row?.delete(+identity.slice(0,i))&&!row.size)deriveRows.delete(key)
 }
};
function derived(id,key,inputs,compute){
 key=String(key);
 const old=deriveRows.get(key)?.get(id),entry=scopeUse('d',old?null:id+'|'+key,old);
/*}else{*/const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
function derived(id,key,inputs,compute){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*/,old=deriveCache.get(identity)/*scoped{*/,entry=scopeUse('d',identity,old)/*}else{*//*}scoped*/;/*}rows*/if(old&&inputs.length===old.inputs.length&&inputs.every((v,i)=>cacheEqual(v,old.inputs[i])))return old.value;const next=compute(),value=old&&cacheEqual(old.value,next)?old.value:next;/*rows{*/
 let row=deriveRows.get(key);
 if(!row)deriveRows.set(key,row=cacheTrack(new Map()));
 row.set(id,/*}else{*/deriveCache.set(identity,/*}rows*/{inputs,value/*scoped{*/,entry/*}else{*//*}scoped*/});return value;}
