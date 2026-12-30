const cacheEqual=(a,b)=>Object.is(a,b)||(Array.isArray(a)&&Array.isArray(b)&&a.length===b.length&&a.every(cacheField,b));
function cacheField(value,index){return cacheEqual(value,this[index])}
