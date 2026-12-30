function $retain(a,b){
  if(!Array.isArray(a)||!Array.isArray(b))return b;
  const n=Math.min(a.length,b.length);
  let i=0;
  if(a.length===b.length){
    for(;i<n;i++){
      const x=a[i],y=b[i];
      if(Object.is(x,y))continue;
      if(!Array.isArray(y)||$retain(x,y)!==x)break;
      b[i]=x;
    }
    if(i===n)return a;
    i++;
  }
  for(;i<n;i++)if(Array.isArray(b[i]))b[i]=$retain(a[i],b[i]);
  return b;
}
