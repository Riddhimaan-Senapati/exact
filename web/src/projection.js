function $projection(id,key,value,check,name){
  const identity=id+'|'+key;
  scopeUse('d',identity);
  const old=deriveCache.get(identity);
  if(old&&cacheEqual(value,old.value))return old.value;
  check(value,name);
  deriveCache.set(identity,{value});
  return value;
}
