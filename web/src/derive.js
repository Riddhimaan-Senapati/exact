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
/*}else{*//*}groups*//*repeated{*/const rootNames=[];
/*}else{*//*}repeated*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){/*repeated{*/
const identity=key===''?(rootNames[id]??=id+'|'):id+'|'+key,old=deriveCache.get(identity);
const owner=routeSeen.deriveOwner??={},tag=old?.tag??'d|'+identity;
if(old?.owner!==owner){
  (routeSeen.entries??=new Set()).add(tag);
  if(old)old.owner=owner;
}
/*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);/*}repeated*/if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value/*repeated{*/,owner,tag/*}else{*//*}repeated*/});return value;}
