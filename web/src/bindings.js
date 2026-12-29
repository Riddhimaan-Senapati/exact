/*shaped{*/function shapeSameInputs(a,b){if(a.length!==b.length)return false;for(let i=0;i<a.length;i++)if(!cacheEqual(a[i],b[i]))return false;return true;}/*}else{*//*}shaped*//*journal{*/const bindingCache=cacheTrack(new Map()),regionCache=cacheTrack(new Map());/*}else{*/const bindingCache=new Map()/*region-cache{*/,regionCache=new Map()/*}else{*//*}region-cache*/;/*}journal*//*leaves{*//*leaf.runtime*//*}else{*//*}leaves*/
/*siblings{*/function stampLocal(slot,key){
  /* Keep numeric increments and distinguish this write from equal scalar inputs. */
  const previous=bindingVersions[slot],stamp=Object(previous+1);
  bindingVersions[slot]=stamp;
  if(cacheUndo&&routeDepth[slot]>0){
    const owner=JSON.parse(key||'[]').slice(0,routeDepth[slot]);
    cacheUndo.write={previous,stamp,path:JSON.stringify(owner).slice(0,-1)};
  }
}
function siblingInputs(identity,key,inputs,old){
  const change=cacheUndo?.write;
  if(!change||!key||inputs.length!==old.inputs.length)return false;
  /* A component fill can read its caller's path. Only compare ordinary row keys. */
  if(key.includes('["'))return false;
  if(key.startsWith(change.path)||change.path.startsWith(key.slice(0,-1)))return false;
  /* A skipped version, including a second write, must refresh the row. */
  for(let i=0;i<inputs.length;i++){
    if(inputs[i]===change.stamp&&old.inputs[i]===change.previous)continue;
    if(!cacheEqual(inputs[i],old.inputs[i]))return false;
  }
  bindingCache.set(identity,{...old,inputs});
  return true;
}
/*}else{*//*}siblings*/function kept(id,key,inputs,compute/*shaped{*/,site/*}else{*//*}shaped*/){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('b',identity);const /*}else{*/,/*}scoped*/old=bindingCache.get(identity);if(old&&/*shaped{*//*siblings{*/(shapeSameInputs(inputs,old.inputs)||siblingInputs(identity,key,inputs,old))/*}else{*/shapeSameInputs(inputs,old.inputs)/*}siblings*//*}else{*/inputs.length===old.inputs.length&&inputs.every((v,i)=>cacheEqual(v,old.inputs[i]))/*}shaped*/)/*scoped{*/{scopeKeep(identity,old.scope);return old.value;}/*}else{*/return old.value;/*}scoped*//*scoped{*/const captured=String(id).startsWith('binding:')?{value:compute(/*shaped{*/site,key,inputs/*}else{*//*}shaped*/)}:scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,old?.value/*}else{*//*}prior*//*}else{*//*}shaped*/),value=captured.value;/*}else{*/const value=compute(/*shaped{*/site,key,inputs/*prior{*/,old?.value/*}else{*//*}prior*//*}else{*//*}shaped*/);/*}scoped*/bindingCache.set(identity,{inputs,value/*scoped{*/,scope:captured.scope/*}else{*//*}scoped*/});/*leaves{*/leafLinks('b|'+identity,value);/*}else{*//*}leaves*/return value;}/*region{*/
function region(id,key,visible,version,compute,members/*flat{*/,site/*}else{*//*}flat*/){const identity=id+'|'+key/*scoped{*/;scopeUse('r',identity);const /*}else{*/,/*}scoped*/old=regionCache.get(identity);if(!visible)/*scoped{*/{const covered=members?scopeCovered(identity,old,version,members/*flat{*/,site,key/*}else{*//*}flat*/):old;scopeKeep(identity,covered?.scope);return covered?.value||[];}/*}else{*/return old?.value||[];/*}scoped*/const inputs=version(/*flat{*/site,key/*}else{*//*}flat*/);if(old&&/*scoped{*/!old.invalid&&/*}else{*//*}scoped*//*flat{*/shapeSameInputs(inputs,old.inputs)/*}else{*/inputs.length===old.inputs.length&&inputs.every((v,i)=>cacheEqual(v,old.inputs[i]))/*}flat*/)/*scoped{*/{scopeKeep(identity,old.scope);return old.value;}/*}else{*/return old.value;/*}scoped*//*scoped{*/const captured=String(id).startsWith('binding:')?{value:compute(/*flat{*/site,key,inputs/*}else{*//*}flat*/)}:scopeCapture(identity,compute/*flat{*/,site,key,inputs/*}else{*//*}flat*/),value=captured.value;/*}else{*/const value=compute(/*flat{*/site,key,inputs/*}else{*//*}flat*/);/*}scoped*/regionCache.set(identity,{inputs,value/*scoped{*/,scope:captured.scope,memberInputs:inputs,members:members?members(/*flat{*/site,key/*}else{*//*}flat*/):[]/*}else{*//*}scoped*/});/*leaves{*/leafLinks('r|'+identity,value);/*}else{*//*}leaves*/return value;}/*}else{*//*}region*/
/*journal{*//*}else{*/function cacheRefuse(){/*leaves{*/leafClear();/*}else{*//*}leaves*//*viewport{*/viewportRollback();/*}else{*//*}viewport*/bindingCache.clear();/*region-cache{*/regionCache.clear();/*}else{*//*}region-cache*//*derives{*/if(typeof deriveCache!=='undefined')deriveCache.clear();/*}else{*//*}derives*/}/*}journal*/
