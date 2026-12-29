const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
function derived(id,key,inputs,compute){/*names{*/const names=cacheUndo&&(cacheUndo.deriveNames??=[]),slot=id&255;
let pair=names&&names[slot];
if(!pair||pair.id!==id||pair.key!==key){
  const identity=id+'|'+key;
  pair={id,key,identity,tag:'d|'+identity};
  if(names)names[slot]=pair;
}
scopeUse(pair.tag);
const identity=pair.identity,/*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*//*}names*/old=deriveCache.get(identity);if(old&&inputs.length===old.inputs.length&&inputs.every((v,i)=>cacheEqual(v,old.inputs[i])))return old.value;const next=compute(),value=old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
