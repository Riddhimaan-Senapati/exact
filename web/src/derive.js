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
/*}else{*//*}groups*//*names{*/const rootNames=[];
function deriveName(id,key){
  const names=key===''?rootNames:cacheUndo&&(cacheUndo.names??=[]),i=id&(key===''?1023:63);
  const previous=names?.[i];
  if(previous?.id===id&&previous.key===key)return previous;
  const identity=id+'|'+key,name={id,key,identity,tag:'d|'+identity};
  if(names)names[i]=name;
  return name;
}
/*}else{*//*}names*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){const /*names{*/name=deriveName(id,key),identity=name.identity;scopeUse(null,name.tag);const /*}else{*/identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*//*}names*/old=deriveCache.get(identity);if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
