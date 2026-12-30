const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
/*groups{*/function shareFields(a,b,groups){
  if(a===b)return b;
  let same=a.length===b.length,out;
  for(let i=0;i<Math.min(a.length,b.length);i++){
    const x=a[i],y=b[i];
    if(Object.is(x,y))continue;
    const value=groups?shareFields(x,y,false):sharePrefix(x,y);
    if(!Object.is(value,x))same=false;
    if(!Object.is(value,y))(out??=b.slice())[i]=value;
  }
  return same?a:out??b;
}
function sharePrefix(x,y){
  if(!Array.isArray(x)||!Array.isArray(y)||x.length!==y.length)return y;
  let shared=false;
  for(let i=0;i<x.length;i++){
    if(Object.is(x[i],y[i]))continue;
    if(!cacheEqual(x[i],y[i])){
      // Bound the copy by the prefix each reader would compare again.
      if(!shared||i*2<x.length)return y;
      const out=y.slice();
      for(let j=0;j<i;j++)out[j]=x[j];
      return out;
    }
    shared=true;
  }
  return x;
}
/*}else{*//*}groups*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
