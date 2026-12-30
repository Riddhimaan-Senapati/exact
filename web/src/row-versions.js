function rowBucket(key){
  let h=0;
  for(let i=key.length;i--;)h=(h*53+key.charCodeAt(i))|0;
  return $bv.length-256+(h&255);
}
function rowEdit(slot,key){
  const path=JSON.parse(key||'[]').slice(0,routeDepth[slot]);
  while(path.length){
    $bv[rowBucket(JSON.stringify(path))]++;
    path.pop();
  }
}
