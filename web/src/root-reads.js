let $roots;
function $rootView(build){
  $roots=Object.create(null);
  try{return build()}finally{$roots=null}
}
function $root(id,read){
  const key=id+'|';
  return k=>{
    if(!$roots||k!=='')return read(k);
    const entry=$roots[id];
    if(entry){
      if(entry.scope!==routeSeen){
        scopeUse('d',key);
        entry.scope=routeSeen;
      }
      return entry.value;
    }
    const value=read(k);
    $roots[id]={scope:routeSeen,value};
    return value;
  }
}
