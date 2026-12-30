/*shaped{*//*probe{*/const shapeStart=new Uint32Array(512);
function shapeMark(n,i){
  const k=n&255,p=shapeStart[k];
  if(i&&i!==p){
    shapeStart[k+256]=!p||i===p+1?i+1:p;
    shapeStart[k]=i;
  }
}
/*}else{*//*}probe*/function shapeSameInputs(a,b){if(a.length!==b.length)return false;/*probe{*/
  if(a.length>=32&&shapeStart[a.length&255]){
    let x=a,y=b,i=shapeStart[a.length&255];
    for(let left=6;left&&i<x.length;left--){
      const u=x[i],v=y[i],k=x.length&255;
      if(Object.is(u,v)){
        if(i===shapeStart[k+256])break;
        i=shapeStart[k+256];continue;
      }
      shapeMark(x.length,i);
      if(!Array.isArray(u)||!Array.isArray(v)||u.length!==v.length)return false;
      x=u;y=v;i=shapeStart[x.length&255];
    }
  }
/*}else{*//*}probe*/for(let i=0;i<a.length;i++)if(!cacheEqual(a[i],b[i]))/*probe{*/{shapeMark(a.length,i);return false;}/*}else{*/return false;/*}probe*/return true;}/*}else{*//*}shaped*//*journal{*/const bindingCache=cacheTrack(new Map()),regionCache=cacheTrack(new Map());/*}else{*/const bindingCache=new Map()/*region-cache{*/,regionCache=new Map()/*}else{*//*}region-cache*/;/*}journal*//*leaves{*//*leaf.runtime*//*}else{*//*}leaves*/
function kept(id,key,inputs,compute/*shaped{*/,site/*}else{*//*}shaped*/){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('b',identity);const /*}else{*/,/*}scoped*/old=bindingCache.get(identity);if(old&&/*shaped{*/shapeSameInputs(inputs,old.inputs)/*}else{*/cacheEqual(inputs,old.inputs)/*}shaped*/){/*scoped{*/scopeKeep(identity,old.scope);/*}else{*//*}scoped*/old.inputs=inputs;return old.value;}/*frame{*/site??=inputs.at(-1);/*}else{*//*}frame*//*scoped{*/const captured=String(id).startsWith('binding:')?{value:compute(/*shaped{*/site,key,inputs/*}else{*//*}shaped*/)}:scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,old?.value/*}else{*//*}prior*//*}else{*//*}shaped*/),value=captured.value;/*}else{*/const value=compute(/*shaped{*/site,key,inputs/*prior{*/,old?.value/*}else{*//*}prior*//*}else{*//*}shaped*/);/*}scoped*/bindingCache.set(identity,{inputs,value/*scoped{*/,scope:captured.scope/*}else{*//*}scoped*/});/*leaves{*/leafLinks('b|'+identity,value);/*}else{*//*}leaves*/return value;}/*region{*/
function region(id,key,visible,version,compute,members/*flat{*/,site/*}else{*//*}flat*/){const identity=id+'|'+key/*scoped{*/;scopeUse('r',identity);const /*}else{*/,/*}scoped*/old=regionCache.get(identity);if(!visible)/*scoped{*/{const covered=members?scopeCovered(identity,old,version,members/*flat{*/,site,key/*}else{*//*}flat*/):old;scopeKeep(identity,covered?.scope);return covered?.value||[];}/*}else{*/return old?.value||[];/*}scoped*/const inputs=version(/*flat{*/site,key/*}else{*//*}flat*/);if(old&&/*scoped{*/!old.invalid&&/*}else{*//*}scoped*//*flat{*/shapeSameInputs(inputs,old.inputs)/*}else{*/cacheEqual(inputs,old.inputs)/*}flat*/)/*scoped{*/{scopeKeep(identity,old.scope);return old.value;}/*}else{*/return old.value;/*}scoped*//*scoped{*/const captured=String(id).startsWith('binding:')?{value:compute(/*flat{*/site,key,inputs/*}else{*//*}flat*/)}:scopeCapture(identity,compute/*flat{*/,site,key,inputs/*}else{*//*}flat*/),value=captured.value;/*}else{*/const value=compute(/*flat{*/site,key,inputs/*}else{*//*}flat*/);/*}scoped*/regionCache.set(identity,{inputs,value/*scoped{*/,scope:captured.scope,memberInputs:inputs,members:members?members(/*flat{*/site,key/*}else{*//*}flat*/):[]/*}else{*//*}scoped*/});/*leaves{*/leafLinks('r|'+identity,value);/*}else{*//*}leaves*/return value;}/*}else{*//*}region*/
/*journal{*//*}else{*/function cacheRefuse(){/*leaves{*/leafClear();/*}else{*//*}leaves*//*viewport{*/viewportRollback();/*}else{*//*}viewport*/bindingCache.clear();/*region-cache{*/regionCache.clear();/*}else{*//*}region-cache*//*derives{*/if(typeof deriveCache!=='undefined')deriveCache.clear();/*}else{*//*}derives*/}/*}journal*/
