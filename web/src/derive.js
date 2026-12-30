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
/*}else{*//*}groups*//*names{*/function deriveName(id,key){
  const names=cacheUndo&&(cacheUndo.names??=new Map());
  let row=names?.get(id);
  if(!row||row.key!==key){
    const name=id+'|'+key;
    if(row?.cold){scopeUse('d',name);return name}
    row={key,name,tag:'d|'+name,owner:null,cold:!!row};
    names?.set(id,row);
  }else row.cold=false;
  const entries=routeSeen.entries??=new Set();
  if(row.owner!==entries)row.owner=entries.add(row.tag);
  return row.name;
}
/*}else{*//*}names*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){const identity=/*names{*/deriveName(id,key),/*}else{*//*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*//*}names*/old=deriveCache.get(identity);if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
