let changedField=0;
function sameRecord(a,b){
  if(a.length!==b.length)return false;
  const first=changedField;
  if(!cacheEqual(a[first],b[first]))return false;
  for(let i=0;i<a.length;i++)if(i!==first&&!cacheEqual(a[i],b[i])){
    changedField=i;
    return false;
  }
  return true;
}
const cacheEqual=(a,b)=>Object.is(a,b)||(Array.isArray(a)&&Array.isArray(b)&&(a.length===/*width*/?sameRecord(a,b):shapeSameInputs(a,b)));
