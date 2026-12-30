const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
/*root-keys{*/const deriveIds=[],deriveTags=[];
function deriveIdentity(id,key){
  if(key!==''){
    const identity=id+'|'+key;
    scopeUse('d',identity);
    return identity;
  }
  // Only the current group of 32 root reads has a shortcut. The set
  // still owns every entry, including those in groups we revisit.
  const identity=deriveIds[id]??=id+'|',group=id>>>5,bit=1<<id;
  if(routeSeen.group!==group){
    routeSeen.group=group;
    routeSeen.bits=bit;
  }else if(routeSeen.bits&bit)return identity;
  else routeSeen.bits|=bit;
  (routeSeen.entries??=new Set()).add(deriveTags[id]??='d|'+identity);
  return identity;
}
/*}else{*//*}root-keys*//*groups{*/function shareFields(a,b,groups){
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
/*}else{*//*}groups*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){const identity=/*root-keys{*/deriveIdentity(id,key),/*}else{*//*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*//*}root-keys*/old=deriveCache.get(identity);if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}
