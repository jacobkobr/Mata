import {mkdtemp,writeFile,readFile,mkdir} from 'node:fs/promises'
import {spawn} from 'node:child_process'
import {resolve,join} from 'node:path'
import {randomBytes,createHash} from 'node:crypto'
import {setTimeout as pause} from 'node:timers/promises'
import {createServer} from 'node:net'
import assert from 'node:assert/strict'
const root=await mkdtemp(resolve('target/oc-home-')), cwd=join(root,'fixture')
await mkdir(cwd)
const models=await (await fetch('http://127.0.0.1:8081/v1/models')).json()
assert(models.data.some(m=>m.id==='mata-local'||m.aliases?.includes('mata-local')))
const marker='apricot'+randomBytes(3).toString('hex')
await writeFile(join(cwd,'marker.txt'),marker)
const password=randomBytes(32).toString('hex')
const env={HOME:root,USERPROFILE:root,APPDATA:root,LOCALAPPDATA:root,TEMP:root,TMP:root,OPENCODE_TEST_HOME:root,OPENCODE_CONFIG_DIR:join(root,'config'),OPENCODE_DB:join(root,'db.sqlite'),OPENCODE_PASSWORD:password}
for(const name of ['SystemRoot','WINDIR','COMSPEC','PATH','PATHEXT','NUMBER_OF_PROCESSORS','PROCESSOR_ARCHITECTURE'])env[name]=process.env[name]
for(const name of ['CONFIG','STATE','DATA','CACHE'])env['XDG_'+name+'_HOME']=join(root,name)
for(const name of ['MODELS_FETCH','AUTOUPDATE','LSP_DOWNLOAD','FILEWATCHER','PROJECT_CONFIG','CLAUDE_CODE','EXTERNAL_SKILLS','SHARE'])env['OPENCODE_DISABLE_'+name]='true'
const settings={apiKey:'local',provider:'mata',baseURL:'http://127.0.0.1:8081/v1'}
const id='mata-local'
env.OPENCODE_CONFIG_CONTENT=JSON.stringify({providers:{mata:{package:'@opencode/ai/providers/openai-compatible',name:'Mata',body:{chat_template_kwargs:{enable_thinking:false}},settings,models:{[id]:{name:'Mata local',limit:{context:8192,output:1024},capabilities:{tools:true}}}}}})
const sock=createServer()
await new Promise(ok=>sock.listen(0,'127.0.0.1',ok))
const port=sock.address().port
await new Promise(ok=>sock.close(ok))
const bin=resolve('target/opencode2-trial/node_modules/@opencode/cli-windows-x64/bin/opencode.exe')
assert.equal(createHash('sha256').update(await readFile(bin)).digest('hex'),'0288c42bedd7c7694e382157f9cbb1b1ea98881b90247ba6c993eed02539cb9b')
const start=performance.now()
const p=spawn(bin,['serve','--hostname','127.0.0.1','--port',String(port)],{env,cwd,windowsHide:true,stdio:'ignore'})

const url='http://127.0.0.1:'+port
const api=async(path,data)=>{
 const res=await fetch(url+'/api/'+path,{method:data?'POST':'GET',headers:{'Content-Type':'application/json',authorization:'Basic '+Buffer.from('opencode:'+password).toString('base64')},body:JSON.stringify(data),signal:AbortSignal.timeout(10000)})
 if(!res.ok)throw Error(path+' '+res.status+' '+(await res.text()).slice(0,450))
 return res.status===204?null:res.json()
}
try{
 let info
 for(let i=0;i<150&&p.exitCode===null;i++){
  try{info=await api('info');break}catch(e){if(i===149)throw e}
  await pause(100)
 }
 if(!info)throw Error('startup failed')
 console.log('ready ms',Math.round(performance.now()-start),p.pid)
 assert.equal((await fetch(url+'/api/info')).status,401)
 console.log('version',info.version)
 const session=(await api('session',{title:'Local test',model:{id,providerID:'mata'},permissions:[{action:'*',resource:'*',effect:'deny'},{action:'read',resource:'marker.txt',effect:'allow'},{action:'edit',resource:'marker.txt',effect:'ask'}]})).data
 const path='session/'+session.id
 console.log('created',session.id,session.model)
 assert.equal(info.version,'2.6.6')
 try {
  await api(path+'/prompt',{text:'Use the read tool once to inspect marker.txt. Return only the exact word it contains. /no_think'})
  let read=false,answered=false
  for(let i=0;i<120;i++){
    await pause(1000)
    const {data}=await api(path+'/message')
    for(const row of data.filter(r=>r.type==='assistant')){
      for(const part of row.content){
        if(part.type==='tool'){
          assert.equal(part.name,'read')
          read ||= JSON.stringify(part.state).includes(marker)
        }
        if(part.type==='text'&&part.text.includes(marker))answered=true
      }
    }
    if(answered&&read)break
  }
  assert(read,'The tool did not retrieve the fixture')
  assert(answered,'No visible answer contained the fixture value')
  assert.equal(await readFile(join(cwd,'marker.txt'),'utf8'),marker)
  console.log('Confirmed a real tool call and answer after ms',Math.round(performance.now()-start))
  if(process.argv.includes('--edit')){
    await api(path+'/prompt',{text:'Use edit on marker.txt to replace the entire existing word with persimmon. Do not use shell. /no_think'})
    let approved=false
    for(let i=0;i<100;i++){
      await pause(750)
      const {data}=await api('permission/request')
      const req=data.find(r=>r.sessionID===session.id)
      if(req){
        assert.equal(req.action,'edit')
        assert.deepEqual(req.resources,['marker.txt'])
        assert(!approved)
        assert.equal(await readFile(join(cwd,'marker.txt'),'utf8'),marker)
        await api(path+'/permission/'+req.id+'/reply',{decision:'once'})
        approved=true
      }
      if(approved&&(await readFile(join(cwd,'marker.txt'),'utf8')).trim()==='persimmon')break
    }
    assert(approved,'No edit approval received')
    assert.equal((await readFile(join(cwd,'marker.txt'),'utf8')).trim(),'persimmon')
    console.log('Confirmed edit after one scoped approval')
  }
 }finally{await api(path+'/interrupt',{}).catch(()=>{})}
}finally{
 if(p.exitCode===null)p.kill()
}
