// Outside a shadow tree, `getRangeAt` reports the tree's host in place of the selected text.
// A collapsed range can be the caret of a focused input. An editor drawn as text keeps its range.
function clearSelection(){
  const root=r.getRootNode(),selection=r.ownerDocument.getSelection();
  if(!selection?.rangeCount)return;
  const range=root.host&&selection.getComposedRanges?.({shadowRoots:[root]})[0]||selection.getRangeAt(0);
  const clears=node=>r.contains(node)&&!(node.nodeType===1?node:node.parentElement).isContentEditable;
  if(!range.collapsed&&clears(range.startContainer)&&clears(range.endContainer))selection.removeAllRanges();
}
