function $retain(a,b){
  if(!Array.isArray(a)||!Array.isArray(b))return b;
  const n=Math.min(a.length,b.length);
  let same=a.length===b.length,rows;
  const key=n>=16&&Array.isArray(a[0])&&Array.isArray(a[1])?
    a[0].findIndex((x,j)=>typeof x==='string'&&x!==a[1][j]):-1;
  for(let i=0;i<n;i++){
    if(Array.isArray(b[i])){
      let row=a[i];
      if(key>=0&&row?.[key]!==b[i][key]){
        if(!rows){
          rows=new Map();
          for(let j=i;j<n;j++)rows.set(a[j]?.[key],a[j]);
        }
        row=rows.get(b[i][key])??row;
      }
      b[i]=$retain(row,b[i]);
    }
    same&&=Object.is(a[i],b[i]);
  }
  return same?a:b;
}
