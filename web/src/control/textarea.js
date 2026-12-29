function writeTextarea(n,t,s=n.value){
  if(s===t)return;
  if(n!==document.activeElement||/*atoms{*/!n._styled&&(/*}else{*//*}atoms*/!s/*control.unsupported*//*atoms{*/)/*}else{*//*}atoms*/){n.value=t;return}
  if(t/*control.single*/)t=t.replace(/[\r\n]/g,'');
  // Replace s[i..j] with t[i..k], keeping the common prefix and suffix.
  let i=0,j=s.length,k=t.length;
  while(i<j&&s[i]===t[i])i++;
  while(i<j&&i<k&&s[j-1]===t[k-1]){j--;k--}
  let {selectionStart:a,selectionEnd:b,selectionDirection}=n;
  if(b>i){
    // Shift a selection in the unchanged suffix. Drop a selection over new text.
    b=b<j?k:b-j+k;
    a=a<j?b:a-j+k
  }
  // A caret at either edge cannot split a grapheme. Both ends of a range share one segmentation.
  if(b&&a<t.length&&Intl.Segmenter){
    const g=new Intl.Segmenter().segment(t);
    for(const p of [a,b]){
      const c=g.containing(p);
      if(c?.index<p)a=b=c.index+c.segment.length
    }
  }
/*atoms{*/  if(n._styled)return n._styled.rewrite(t,a,b);
/*}else{*//*}atoms*/  n.setRangeText(t.slice(i,k),i,j);
  n.setSelectionRange(a,b,selectionDirection)
}
