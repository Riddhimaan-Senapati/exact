function $moved(a,b,n){
  if(!Array.isArray(a[0])||!Array.isArray(a[1])||a[0].length!==a[1].length)return;
  const k=a[0].findIndex((v,j)=>(typeof v==='string'||typeof v==='number')&&v!==a[1][j]);
  if(k<0)return;
  let i=0;
  while(i<n&&a[i]?.[k]===b[i]?.[k])i++;
  if(i===n)return;
  for(let j=i+1;j<a.length||j<b.length;j++){
    if(a[j]?.[k]===b[i]?.[k]||b[j]?.[k]===a[i]?.[k]){
      const rows=new Map();
      for(;i<a.length;i++)rows.set(a[i]?.[k],a[i]);
      return {rows,k};
    }
  }
}
function $retain(a,b){
  if(!Array.isArray(a)||!Array.isArray(b))return b;
  const n=Math.min(a.length,b.length),m=n>=16&&a.length<=2*n?$moved(a,b,n):null;
  let same=a.length===b.length;
  for(let i=0;i<(m?b.length:n);i++){
    if(Array.isArray(b[i])){
      let row=a[i];
      if(m&&row?.[m.k]!==b[i][m.k])row=m.rows.get(b[i][m.k])??row;
      b[i]=$retain(row,b[i]);
    }
    same&&=Object.is(a[i],b[i]);
  }
  return same?a:b;
}
