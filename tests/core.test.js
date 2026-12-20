const {test}=require('node:test');const assert=require('node:assert/strict');const {validate,diff,apply}=require('../src/core.js');
const leaf=(id,value)=>({id,component:{type:'text',value},children:[]});
const tree=children=>({id:0,component:{type:'column',spacing:8},children});
test('insert remove reorder update',()=>{const a=tree([leaf(1,'a'),leaf(2,'b')]),b=tree([leaf(2,'B'),leaf(3,'c')]);assert.deepEqual(apply(a,diff(a,b)),b);});
test('reject duplicate IDs',()=>assert.throws(()=>validate(tree([leaf(1,'a'),leaf(1,'b')]))));
test('nested deterministic randomized round trips',()=>{let s=42;const rand=()=>((s=Math.imul(s,1664525)+1013904223|0)>>>0)/4294967296;function gen(){return tree([1,2,3].filter(()=>rand()>.3).sort((a,b)=>a-b).map(id=>({id,component:{type:'row',spacing:4},children:[leaf(id+10,String(rand()))]})));}for(let i=0;i<1000;i++){const a=validate(gen()),b=validate(gen());assert.deepEqual(apply(a,diff(a,b)),b);}});
