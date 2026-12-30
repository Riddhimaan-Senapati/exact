/*shaped{*//*repeat{*/const changePath=new Uint32Array(8);
let pathSize=0,wideEnd=0;
/*}else{*//*}repeat*/function shapeSameInputs(a,b){if(a.length!==b.length)return false;/*repeat{*/
  if(a.length>=64)for(let x=a,y=b,k=wideEnd;k>0;){
    const i=changePath[--k];
    if(i>=x.length)break;
    x=x[i];
    y=y[i];
    if(Object.is(x,y))break;
    if(!Array.isArray(x)||!Array.isArray(y)||x.length!==y.length)return false;
  }
  /*}else{*//*}repeat*/for(let i=0;i<a.length;i++)/*repeat{*/{
    const x=a[i],y=b[i];
    if(cacheEqual(x,y))continue;
    if(!Array.isArray(x)||!Array.isArray(y)||x.length!==y.length)pathSize=0;
    if(pathSize<changePath.length){
      changePath[pathSize++]=i;
      if(a.length>=64)wideEnd=pathSize;
    }
    return false;
  }
  /*}else{*/if(!cacheEqual(a[i],b[i]))return false;/*}repeat*/return true;}/*}else{*//*}shaped*//*journal{*/const bindingCache=cacheTrack(new Map()),regionCache=cacheTrack(new Map());/*}else{*/const bindingCache=new Map()/*region-cache{*/,regionCache=new Map()/*}else{*//*}region-cache*/;/*}journal*//*leaves{*//*leaf.runtime*//*}else{*//*}leaves*/
function kept(id,key,inputs,compute/*shaped{*/,site/*}else{*//*}shaped*/){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('b',identity);const /*}else{*/,/*}scoped*/old=bindingCache.get(identity);if(old&&/*shaped{*/shapeSameInputs(inputs,old.inputs)/*}else{*/cacheEqual(inputs,old.inputs)/*}shaped*/){/*scoped{*/scopeKeep(identity,old.scope);/*}else{*//*}scoped*/old.inputs=inputs;return old.value;}/*frame{*/site??=inputs.at(-1);/*}else{*//*}frame*//*scoped{*/const captured=String(id).startsWith('binding:')?{value:compute(/*shaped{*/site,key,inputs/*}else{*//*}shaped*/)}:scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,old?.value/*}else{*//*}prior*//*}else{*//*}shaped*/),value=captured.value;/*}else{*/const value=compute(/*shaped{*/site,key,inputs/*prior{*/,old?.value/*}else{*//*}prior*//*}else{*//*}shaped*/);/*}scoped*/bindingCache.set(identity,{inputs,value/*scoped{*/,scope:captured.scope/*}else{*//*}scoped*/});/*leaves{*/leafLinks('b|'+identity,value);/*}else{*//*}leaves*/return value;}/*region{*/
function region(id,key,visible,version,compute,members/*flat{*/,site/*}else{*//*}flat*/){const identity=id+'|'+key/*scoped{*/;scopeUse('r',identity);const /*}else{*/,/*}scoped*/old=regionCache.get(identity);if(!visible)/*scoped{*/{const covered=members?scopeCovered(identity,old,version,members/*flat{*/,site,key/*}else{*//*}flat*/):old;scopeKeep(identity,covered?.scope);return covered?.value||[];}/*}else{*/return old?.value||[];/*}scoped*/const inputs=version(/*flat{*/site,key/*}else{*//*}flat*/);if(old&&/*scoped{*/!old.invalid&&/*}else{*//*}scoped*//*flat{*/shapeSameInputs(inputs,old.inputs)/*}else{*/cacheEqual(inputs,old.inputs)/*}flat*/)/*scoped{*/{scopeKeep(identity,old.scope);return old.value;}/*}else{*/return old.value;/*}scoped*//*scoped{*/const captured=String(id).startsWith('binding:')?{value:compute(/*flat{*/site,key,inputs/*}else{*//*}flat*/)}:scopeCapture(identity,compute/*flat{*/,site,key,inputs/*}else{*//*}flat*/),value=captured.value;/*}else{*/const value=compute(/*flat{*/site,key,inputs/*}else{*//*}flat*/);/*}scoped*/regionCache.set(identity,{inputs,value/*scoped{*/,scope:captured.scope,memberInputs:inputs,members:members?members(/*flat{*/site,key/*}else{*//*}flat*/):[]/*}else{*//*}scoped*/});/*leaves{*/leafLinks('r|'+identity,value);/*}else{*//*}leaves*/return value;}/*}else{*//*}region*/
/*journal{*//*}else{*/function cacheRefuse(){/*leaves{*/leafClear();/*}else{*//*}leaves*//*viewport{*/viewportRollback();/*}else{*//*}viewport*/bindingCache.clear();/*region-cache{*/regionCache.clear();/*}else{*//*}region-cache*//*derives{*/if(typeof deriveCache!=='undefined')deriveCache.clear();/*}else{*//*}derives*/}/*}journal*/
