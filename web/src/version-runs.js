function $versions(a,b){
  const pack=v=>Math.max(...v)<=65535?String.fromCharCode(...v):false;
  const text=$bv.text??=pack($bv);
  if(text)return text.slice(a,b);
  const run=$bv.slice(a,b);
  return pack(run)||run;
}
