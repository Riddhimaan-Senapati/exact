function writeTextarea(n,t,s=n.value){
  if(s===t)return;
  if(n!==document.activeElement||/*atoms{*/!n._styled&&(/*}else{*//*}atoms*/!s/*control.unsupported*//*atoms{*/)/*}else{*//*}atoms*/){n.value=t;return}
  if(t/*control.single*/)t=t.replace(/[\r\n]/g,'');
  // Replace s[i..j] with t[i..k], keeping the common prefix and suffix.
  let i=0,j=s.length,k=t.length,
      a=n.selectionStart,b=n.selectionEnd,d=n.selectionDirection;
  while(i<j&&s[i]===t[i])i++;
  while(i<j&&i<k&&s[j-1]===t[k-1]){j--;k--}
  if(b>i){
    // Shift a selection in the unchanged suffix. Drop a selection over new text.
    b=b<j?k:b-j+k;
    a=a<j?b:a-j+k
  }
  // A caret at either edge cannot split a grapheme. Both ends of a range share one segmentation.
  let g;
  for(const p of [a,b])if(p&&t[p]&&Intl.Segmenter){
    const c=(g??=new Intl.Segmenter().segment(t)).containing(p);
    if(c.index<p)a=b=c.index+c.segment.length
  }
/*atoms{*/  if(n._styled)return n._styled.rewrite(t,a,b);
/*}else{*//*}atoms*/  n.setRangeText(k>i?t.slice(i,k):'',i,j);
  n.setSelectionRange(a,b,d)
}
