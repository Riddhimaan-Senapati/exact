function $advance(i){
  $bv[i]++;
  if($bv.text){
    if($bv.changed==null)$bv.changed=i;
    else if($bv.changed!==i)$bv.text=null;
  }
}
function $versions(a,b){
  const i=$bv.changed,t=$bv.text;
  if(i!=null){
    if(t)$bv.text=$bv[i]<=65535&&t.slice(0,i)+String.fromCharCode($bv[i])+t.slice(i+1);
    $bv.changed=null;
  }
  const pack=v=>Math.max(...v)<=65535?String.fromCharCode(...v):false;
  const text=$bv.text??=pack($bv);
  if(text)return text.slice(a,b);
  const run=$bv.slice(a,b);
  return pack(run)||run;
}
