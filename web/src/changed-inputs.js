const $firstChange=new WeakMap();
function $compareRows(a,b){
  const n=a.length;
  if(n!==b.length)return false;
  const at=n>=32?$firstChange.get(a):undefined;
  if(!(at<n))return shapeSameInputs(a,b);
  if(!cacheEqual(a[at],b[at]))return false;
  for(let i=0;i<n;i++)if(i!==at&&!cacheEqual(a[i],b[i]))return false;
  return true;
}
