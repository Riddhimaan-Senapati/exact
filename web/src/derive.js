const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
/*groups{*/function shareFields(a,b,groups){
  if(a===b)return b;
  let same=a.length===b.length,out;
  for(let i=0;i<Math.min(a.length,b.length);i++){
    const x=a[i],y=b[i];
    if(Object.is(x,y))continue;
    const value=groups?shareFields(x,y,false):cacheEqual(x,y)?x:y;
    if(!Object.is(value,x))same=false;
    if(!Object.is(value,y))(out??=b.slice())[i]=value;
  }
  return same?a:out??b;
}
/*}else{*//*}groups*//*direct{*/const $rootRead=(id,read,compute)=>()=>derived(id,'',read(),compute);
/*}else{*//*}direct*//*readers{*/function $rootRead(id,read,compute){
  const identity=id+'|',entry='d|'+identity;
  return ()=>{
    const inputs=read();
    scopeUse(entry);
    return $deriveValue(identity,inputs,compute);
  };
}
/*}else{*//*}readers*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d|'+identity);/*readers{*/return $deriveValue(identity,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/)}
function $deriveValue(identity,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){/*}else{*//*}readers*/const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
