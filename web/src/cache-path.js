const cachePath=new Uint32Array(256);
const cacheEqual=(a,b)=>Object.is(a,b)||cacheContentsEqual(a,b);
function cacheMismatch(a,b,start){
  for(let j=start;j<start+4;j++){
    const i=cachePath[j];
    if(i>=a.length)return false;
    a=a[i];b=b[i];
    if(Object.is(a,b))return false;
    if(!Array.isArray(a)||!Array.isArray(b)||a.length!==b.length)return true;
  }
  return false;
}
function cacheContentsEqual(a,b){
  if(!Array.isArray(a)||!Array.isArray(b)||a.length!==b.length)return false;
  const start=(a.length&63)*4;
  if(a.length>=64&&cacheMismatch(a,b,start))return false;
  for(let i=0;i<a.length;i++){
    const x=a[i],y=b[i];
    if(Object.is(x,y)||cacheContentsEqual(x,y))continue;
    if(Array.isArray(x)){
      const next=(x.length&63)*4;
      cachePath.copyWithin(start+1,next,next+3);
    }
    cachePath[start]=i;
    return false;
  }
  return true;
}
