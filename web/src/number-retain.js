function $retain(a,b){
  if(!Array.isArray(a)||!Array.isArray(b))return b;
  const n=Math.min(a.length,b.length),first=a[0],next=b[0];
  let same=a.length===b.length,shift=0,field;
  // Both ends suggest a short slide. Only the recursive comparison can accept a match.
  if(same&&n>=16&&Array.isArray(first)&&Array.isArray(next)){
    field=first.findIndex((v,j)=>(typeof v==='string'||typeof v==='number')&&!Object.is(v,next[j]));
    if(field>=0)for(let i=1;i<=8;i++){
      if(a[i]?.[field]===next[field]&&a[n-1]?.[field]===b[n-i-1]?.[field]){shift=i;break;}
      if(b[i]?.[field]===first[field]&&b[n-1]?.[field]===a[n-i-1]?.[field]){shift=-i;break;}
    }
  }
  for(let i=0;i<n;i++){
    if(Array.isArray(b[i])){
      const moved=shift&&!Array.isArray(b[i][field])&&!Object.is(a[i]?.[field],b[i][field]);
      b[i]=$retain(a[moved?i+shift:i],b[i]);
    }
    same&&=Object.is(a[i],b[i]);
  }
  return same?a:b;
}
