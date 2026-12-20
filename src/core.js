'use strict';
(function(root){
function validate(tree){
 const ids=new Set();
 function visit(n,depth){
  if(!n||!Number.isInteger(n.id)||n.id<0||n.id>4294967295||ids.has(n.id)||depth>32||ids.size>=4096||!Array.isArray(n.children))throw Error('invalid tree');
  ids.add(n.id); const c=n.component;
  if(!c||!['column','row','text','button'].includes(c.type))throw Error('invalid component');
  if(c.type==='text'||c.type==='button'){if(n.children.length||typeof c[c.type==='text'?'value':'label']!=='string')throw Error('invalid leaf');}
  else if(!Number.isInteger(c.spacing)||c.spacing<0||c.spacing>4294967295)throw Error('invalid spacing');
  n.children.forEach(x=>visit(x,depth+1));
 }
 visit(tree,0);return tree;
}
function diff(old,next){
 if(!old||old.id!==next.id||old.component.type!==next.component.type)return {kind:'replace',node:next};
 const previous=new Map(old.children.map(n=>[n.id,n]));
 return {kind:'reuse',id:next.id,component:next.component,children:next.children.map(n=>diff(previous.get(n.id),n))};
}
function apply(old,p){
 if(p.kind==='replace')return structuredClone(p.node);
 if(!old||old.id!==p.id)throw Error('patch mismatch');
 const previous=new Map(old.children.map(n=>[n.id,n]));
 return {id:p.id,component:structuredClone(p.component),children:p.children.map(x=>apply(previous.get(x.kind==='replace'?x.node.id:x.id),x))};
}
const api={validate,diff,apply};if(typeof module!=='undefined')module.exports=api;else root.RuiCore=api;
})(globalThis);
