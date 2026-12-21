import {writeFile} from 'node:fs/promises'
import assert from 'node:assert/strict'
const base='http://127.0.0.1:8081/v1'
const meta=await (await fetch(base+'/models')).json()
const model='mata-local'
assert(meta.data.some(m=>m.id===model||m.aliases?.includes(model)))
const tools=[{type:'function',function:{name:'read_file',description:'Read a file in the project',parameters:{type:'object',properties:{path:{type:'string'}},required:['path']}}}]
const messages=[{role:'user',content:'Use read_file to inspect marker.txt and return only the word it contains. /no_think'}]
async function ask(){
 const start=performance.now()
 const r=await fetch(base+'/chat/completions',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({model,messages,chat_template_kwargs:{enable_thinking:false},stream:true,tools,temperature:0,max_tokens:400,stream_options:{include_usage:true}})})
 if(!r.ok)throw Error(await r.text())
 let pending='',usage,first,content='',id='',name='',args=''
 for await(const bytes of r.body.pipeThrough(new TextDecoderStream())){
  pending+=bytes
  const rows=pending.split('\n');pending=rows.pop()
  for(const row of rows){
    if(!row.startsWith('data: ')||row.includes('[DONE]')) continue
    const obj=JSON.parse(row.slice(6)),d=obj.choices[0]?.delta
    if(d?.tool_calls||d?.content)first??=Math.round(performance.now()-start)
    usage=obj.usage||usage
    content+=d?.content??''
    const tool=d?.tool_calls?.[0]
    name+=tool?.function?.name??'';id+=tool?.id??'';args+=tool?.function?.arguments??''
  }
 }
 console.log({first,usage,content,name,args})
 return {id,name,args,content}
}
const call=await ask()
assert.equal(call.name,'read_file')
assert.equal(JSON.parse(call.args).path,'marker.txt')
const marker='apricot'+crypto.randomUUID().slice(0,6)
await writeFile('target/marker.txt',marker)
const {readFile}=await import('node:fs/promises')
messages.push({role:'assistant',content:'',tool_calls:[{type:'function',id:call.id,function:{name:call.name,arguments:call.args}}]},{role:'tool',tool_call_id:call.id,content:await readFile('target/marker.txt','utf8')})
const reply=await ask()
assert(reply.content.includes(marker))
await writeFile('target/local-reply.txt','**'+model+'**\n\n'+messages[0].content+'\n\n`'+call.name+'('+call.args+')`\n\n'+reply.content)
