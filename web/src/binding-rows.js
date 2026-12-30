function memberRows(rows,key,k,id,children,items){
const prefix=(k?.length>2?k.slice(0,-1)+',':'[')+'['+id+',';
return each(rows,key,(row,token)=>{
const k=prefix+JSON.stringify(token)+']]';
if(!children)return ['p|'+k];
return ['p|'+k,...children(items?[row[0],row[1],...items]:row,k)];
});
}
