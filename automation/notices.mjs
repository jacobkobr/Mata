// Native and WASM packages resolved from the same locked graphs used to build Mata.
// Include build-time tooling too, so references to it are available in offline builds.
import {execFileSync} from 'node:child_process'
import {readFile,readdir} from 'node:fs/promises'
import {resolve,dirname} from 'node:path'
import {createHash} from 'node:crypto'
import {fileURLToPath} from 'node:url'
const root=fileURLToPath(new URL('../',import.meta.url))
export async function notices(){
 const groups=new Map()
 function add(pkg,text){
   const content=text.replaceAll('\r\n','\n').trim()
   const id=createHash('sha256').update(content).digest('hex')
   if(!groups.has(id))groups.set(id,{content,packages:new Set()})
   groups.get(id).packages.add(pkg)
 }
 for(const [name,path] of [['Geist','web/assets/geist-LICENSE.txt'],['Geist Mono','web/assets/geist-mono-LICENSE.txt'],['Lucide','web/icons/LICENSE'],['OpenCode 2.6.6 (optional service, distributed separately)','web/assets/OpenCode-LICENSE.txt']]){
   add(name,await readFile(resolve(root,path),'utf8'))
 }
 const crates=new Map()
 for(const [target,app] of [['x86_64-pc-windows-msvc','mata'],['wasm32-unknown-unknown','mata-ui']]){
   const meta=JSON.parse(execFileSync('cargo',['metadata','--frozen','--format-version','1','--filter-platform',target],{cwd:root,maxBuffer:48*1024*1024,windowsHide:true,encoding:'utf8'}))
   const nodes=new Map(meta.resolve.nodes.map(n=>[n.id,n]))
   const active=new Set([meta.packages.find(p=>p.name===app&&!p.source).id])
   for(const id of active)for(const d of nodes.get(id).deps)if(d.dep_kinds.some(k=>k.kind!=='dev'))active.add(d.pkg)
   for(const p of meta.packages)if(p.source&&active.has(p.id))crates.set(p.id,p)
 }
 const supplement=JSON.parse(await readFile(resolve(root,'automation/crate-notices.json'),'utf8'))
 const index=[]
 const missing=[]
 for(const [id,p] of [...crates].sort(([a],[b])=>a.localeCompare(b))){
   const dir=dirname(p.manifest_path)
   const label=p.name+' '+p.version
   index.push(label+'   '+(p.license??'See notices')+'   https://crates.io/crates/'+p.name+'/'+p.version)
   const names=(await readdir(dir,{withFileTypes:true})).filter(f=>f.isFile()&&/^(licen[sc]e|copying|copyright|notice|unlicense)(\b|_)/i.test(f.name)).map(f=>f.name).sort()
   if(p.license_file)names.push(p.license_file)
   if(!names.length){
     const entry=supplement.find(entry=>entry.packages.includes(label))
     if(entry){add(label,entry.text);continue}
     index.push('  '+p.repository+'   '+p.authors.join(', '))
     const vcs=await readFile(resolve(dir,'.cargo_vcs_info.json'),'utf8').then(JSON.parse).catch(()=>null)
     missing.push({label,repository:p.repository,rev:vcs?.git?.sha1,dir})
   }
   for(const name of names)add(label,await readFile(resolve(dir,name),'utf8'))
 }
 if (process.env.MATA_AUDIT_LICENSES) {
   const {writeFile}=await import('node:fs/promises')
   await writeFile(resolve(root,'target/notice-audit.json'),JSON.stringify(missing))
 }
 console.log(crates.size,'Rust packages.',missing.length,'without root notice files.')
 const sections=Array.from(groups.values(),g=>[...g.packages].join(', ')+'\n\n'+g.content)
 return ['Mata • Open-source licenses','Fonts, icons, optional components and Rust dependencies (including build tools)',index.join('\n'),...sections,'Editor and terminal renderers'].join('\n\n')
}
