const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
/*groups{*/function shareFields(a,b,depth){
  if(a===b)return b;
  let same=a.length===b.length,out;
  for(let i=0;i<Math.min(a.length,b.length);i++){
    const x=a[i],y=b[i];
    if(Object.is(x,y))continue;
    const rows=depth===2||depth===1&&Array.isArray(x)&&Array.isArray(y)&&Array.isArray(y[0]);
    const value=rows?shareFields(x,y,depth-1):cacheEqual(x,y)?x:y;
    if(!Object.is(value,x)){
      // Stop when no reader would compare a fresh prefix again.
      if(!depth&&!out)return b;
      same=false;
    }
    if(!Object.is(value,y))(out??=b.slice())[i]=value;
  }
  return same?a:out??b;
}
/*}else{*//*}groups*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,2):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
